//! Application state and lifecycle (`iced::daemon`).
//!
//! `update` returns [`Effect`]s instead of iced tasks so lifecycle decisions are
//! unit-testable; [`App::perform`] turns them into tasks.

use std::sync::Arc;
use std::time::Duration;

use iced::{Element, Size, Subscription, Task, Theme, window};
use tokio::sync::mpsc::UnboundedSender;
use tt_core::local_only::LocalItem;
use tt_core::model::{AccountId, EntryId, SyncMode};
use tt_core::onboarding;
use tt_core::registry::ProviderRegistry;
use tt_core::secrets::KeyringSecrets;
use tt_core::settings::{Settings, SettingsStore, ThemePreference};
use tt_core::worker::{self, AppState, Change, Command, CoreConfig};
use tt_platform::single_instance::InstanceHandle;

use crate::ui::connect::{self, Flow};
use crate::{theme, ui};

/// How long Quit waits for the core worker before exiting anyway.
pub const QUIT_TIMEOUT: Duration = Duration::from_secs(5);

/// Which window a connect flow belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    Welcome,
    Settings,
}

/// The app's windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WindowKind {
    Main,
    Settings,
    /// First-run welcome dialog.
    Welcome,
}

#[derive(Debug, Clone)]
pub enum Message {
    Core(worker::Event),
    /// A second instance was launched.
    Activate,
    /// macOS: the Dock icon was clicked.
    Reopen,
    /// macOS: Quit from the app menu, Dock or logout; needs a terminate reply.
    TerminateRequested,
    WindowOpened(WindowKind, window::Id),
    CloseRequested(window::Id),
    /// Close the main window if it is open (single-instance `close-window` request).
    CloseMainWindow,
    WindowClosed(window::Id),
    WindowFocused,
    OsThemeDetected(Theme),
    ThemeChanged(ThemePreference),
    Quit,
    QuitTimedOut,
    ShowAbout(bool),
    StartForm(ui::start_form::Msg),
    Running(ui::running_entry::Msg),
    History(ui::history::Msg),
    Edit(ui::edit_entry::Msg),
    /// Answer to "Delete this entry?".
    ConfirmDelete(bool),
    /// While the main window is open: every second while an entry runs,
    /// otherwise every minute.
    Tick,
    StartAtLoginToggled(bool),
    StartAtLoginApplied(Result<(), String>),
    OpenSettings,
    /// Connection status clicked: check now and push pending changes.
    RetryNow,
    DismissNotice,
    // Accounts and onboarding.
    Connect(Owner, connect::Msg),
    AddAccount,
    CancelConnect,
    /// Welcome dialog: continue without an account.
    ContinueLocal,
    MakeCurrent(Option<AccountId>),
    AskRemove(Option<AccountId>),
    ConfirmRemove(AccountId),
    RefreshCatalog,
    /// Ask the catch-up question for the current account.
    SyncEntries,
    /// Re-enter credentials for an account that needs attention.
    Reconnect(AccountId),
    DefaultSyncMode(AccountId, SyncMode),
    LocalKindChanged(LocalItem),
    LocalNameChanged(String),
    AddLocalItem,
    // Catch-up question.
    CatchUp,
    DismissCatchUp,
    CatchUpDetails,
    IncludeUnmatched(bool),
}

/// Side effects requested by [`App::update`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    OpenWindow(WindowKind),
    FocusWindow(window::Id),
    CloseWindow(window::Id),
    DetectTheme,
    /// Background launch: give focus back to the previously active app.
    ReturnFocus,
    StartQuitTimer,
    /// End the process (event loop exit).
    Exit,
    /// macOS: allow the pending `applicationShouldTerminate:`.
    ReplyTerminate,
    ApplyStartAtLogin(bool),
    OpenUrl(String),
}

/// State of one window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowState {
    Closed,
    Opening,
    Open(window::Id),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lifecycle {
    Running,
    Quitting,
    Done,
}

#[derive(Debug, Clone, Copy)]
struct Windows {
    main: WindowState,
    settings: WindowState,
    welcome: WindowState,
}

impl Windows {
    fn get(&self, kind: WindowKind) -> WindowState {
        match kind {
            WindowKind::Main => self.main,
            WindowKind::Settings => self.settings,
            WindowKind::Welcome => self.welcome,
        }
    }

    fn set(&mut self, kind: WindowKind, state: WindowState) {
        match kind {
            WindowKind::Main => self.main = state,
            WindowKind::Settings => self.settings = state,
            WindowKind::Welcome => self.welcome = state,
        }
    }

    fn kind_of(&self, id: window::Id) -> Option<WindowKind> {
        [WindowKind::Main, WindowKind::Settings, WindowKind::Welcome]
            .into_iter()
            .find(|k| self.get(*k) == WindowState::Open(id))
    }

    fn open_ids(&self) -> Vec<window::Id> {
        [self.main, self.settings, self.welcome]
            .into_iter()
            .filter_map(|w| match w {
                WindowState::Open(id) => Some(id),
                _ => None,
            })
            .collect()
    }
}

/// Launch-time behavior switches.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    /// Register/unregister the OS login item (off for isolated profiles).
    pub manage_login_items: bool,
    /// Open windows without taking focus.
    pub background: bool,
    /// 24-hour or AM/PM times.
    pub time_format: ui::TimeFormat,
}

/// Everything [`App::new`] needs from the outside world.
pub struct Deps {
    pub store: SettingsStore,
    pub settings: Settings,
    pub options: Options,
    /// Released on Quit so a relaunch during shutdown starts a fresh instance.
    pub instance: Option<InstanceHandle>,
    /// Core worker configuration (store, providers, secrets).
    pub core: CoreConfig,
}

impl Deps {
    /// Default settings and options; an in-memory store, no providers and no
    /// credential store (tests).
    pub fn new(store: SettingsStore) -> Self {
        let mut core = CoreConfig::new(
            store.clone(),
            None,
            ProviderRegistry::new(),
            Arc::new(KeyringSecrets::unavailable()),
        );
        core.watch_network = false;
        Self {
            store,
            settings: Settings::default(),
            options: Options::default(),
            instance: None,
            core,
        }
    }
}

#[allow(clippy::struct_excessive_bools)] // independent flags
pub struct App {
    windows: Windows,
    lifecycle: Lifecycle,
    /// macOS asked to terminate and waits for our reply.
    terminate_pending: bool,
    core: Option<UnboundedSender<Command>>,
    core_state: AppState,
    core_config: CoreConfig,
    settings: Settings,
    /// Settings changed before the core worker was ready.
    unsaved: bool,
    start_at_login_error: Option<String>,
    save_error: Option<String>,
    show_about: bool,
    /// Detected OS theme; `None` until detected.
    os_theme: Option<Theme>,
    options: Options,
    instance: Option<InstanceHandle>,
    /// The onboarding decision was made (first state from core).
    onboarding_checked: bool,
    welcome_flow: Flow,
    /// "Add account" or re-enter credentials in settings.
    settings_flow: Option<Flow>,
    confirm_remove: Option<AccountId>,
    catch_up_details: bool,
    include_unmatched: bool,
    local_kind: LocalItem,
    local_name: String,
    notice: Option<String>,
    start_form: ui::start_form::StartForm,
    running_view: ui::running_entry::RunningView,
    history: ui::history::HistoryView,
    edit: Option<ui::edit_entry::EditDialog>,
    /// A saved edit until core accepts or refuses it.
    saved_edit: Option<ui::edit_entry::EditDialog>,
    /// The entry the delete question is about, with its label.
    confirm_delete: Option<(EntryId, String)>,
    /// Wall clock for the views (elapsed time, "now"); updated by ticks and
    /// state snapshots.
    pub(crate) now: jiff::Timestamp,
}

impl App {
    pub fn new(deps: Deps) -> Self {
        Self {
            windows: Windows {
                main: WindowState::Closed,
                settings: WindowState::Closed,
                welcome: WindowState::Closed,
            },
            lifecycle: Lifecycle::Running,
            terminate_pending: false,
            core: None,
            core_state: AppState::default(),
            core_config: deps.core,
            settings: deps.settings,
            unsaved: false,
            start_at_login_error: None,
            save_error: None,
            show_about: false,
            os_theme: None,
            options: deps.options,
            instance: deps.instance,
            onboarding_checked: false,
            welcome_flow: Flow::new(),
            settings_flow: None,
            confirm_remove: None,
            catch_up_details: false,
            include_unmatched: true,
            local_kind: LocalItem::default(),
            local_name: String::new(),
            notice: None,
            start_form: ui::start_form::StartForm::default(),
            running_view: ui::running_entry::RunningView::default(),
            history: ui::history::HistoryView::default(),
            edit: None,
            saved_edit: None,
            confirm_delete: None,
            now: jiff::Timestamp::now(),
        }
    }

    /// Initial state plus the effects of launching: open the main window and
    /// reconcile the login item with the settings.
    pub fn boot(deps: Deps) -> (Self, Vec<Effect>) {
        let mut app = Self::new(deps);
        let mut effects = app.show(WindowKind::Main);
        if app.options.manage_login_items {
            effects.push(Effect::ApplyStartAtLogin(app.settings.start_at_login));
        }
        (app, effects)
    }

    pub fn window(&self) -> WindowState {
        self.windows.main
    }

    pub fn window_state(&self, kind: WindowKind) -> WindowState {
        self.windows.get(kind)
    }

    pub fn core_state(&self) -> &AppState {
        &self.core_state
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// `None` lets iced follow the system theme.
    pub fn theme(&self) -> Option<Theme> {
        theme::resolve(self.settings.theme, self.os_theme.clone())
    }

    /// With the `system` setting, the OS theme is re-read when a window opens
    /// or gains focus; no polling while no window is open.
    fn detect_theme(&self) -> Vec<Effect> {
        if self.settings.theme == ThemePreference::System {
            vec![Effect::DetectTheme]
        } else {
            vec![]
        }
    }

    /// Opens the edit dialog for a listed or the running entry.
    fn open_edit(&mut self, id: EntryId) {
        let entry = self
            .core_state
            .running
            .iter()
            .chain(self.core_state.history.iter())
            .find(|e| e.id == id);
        if let Some(entry) = entry {
            let (dialog, preview) = ui::edit_entry::EditDialog::open(entry, &self.core_state);
            self.edit = Some(dialog);
            self.send(preview);
        }
    }

    fn send(&mut self, command: Command) {
        if let Some(tx) = &self.core
            && tx.send(command).is_err()
        {
            tracing::warn!("core worker is gone");
        }
    }

    #[allow(clippy::too_many_lines)] // one arm per message
    pub fn update(&mut self, message: Message) -> Vec<Effect> {
        tracing::debug!(?message, "update");
        match message {
            Message::Core(event) => self.on_core_event(event),
            Message::Activate | Message::Reopen => self.show(WindowKind::Main),
            Message::TerminateRequested => {
                self.terminate_pending = true;
                if self.lifecycle == Lifecycle::Done {
                    vec![Effect::ReplyTerminate]
                } else {
                    self.quit()
                }
            }
            Message::WindowOpened(_, id) if self.lifecycle != Lifecycle::Running => {
                vec![Effect::CloseWindow(id)]
            }
            Message::WindowOpened(kind, id) => {
                self.windows.set(kind, WindowState::Open(id));
                if kind == WindowKind::Main {
                    self.now = jiff::Timestamp::now();
                    self.send(Command::WindowOpened);
                }
                let mut effects = self.detect_theme();
                if self.options.background {
                    effects.push(Effect::ReturnFocus);
                }
                effects
            }
            Message::CloseRequested(id) => self.close_window(id),
            Message::CloseMainWindow => match self.windows.main {
                WindowState::Open(id) => self.close_window(id),
                _ => vec![],
            },
            Message::WindowClosed(id) => {
                self.forget_window(id);
                vec![]
            }
            Message::WindowFocused => self.detect_theme(),
            Message::OsThemeDetected(theme) => {
                self.os_theme = Some(theme);
                vec![]
            }
            Message::ThemeChanged(preference) => {
                self.settings.theme = preference;
                self.save_settings();
                self.detect_theme()
            }
            Message::Quit => self.quit(),
            Message::QuitTimedOut => {
                if self.lifecycle == Lifecycle::Quitting {
                    tracing::warn!("core worker did not stop in time; exiting anyway");
                }
                self.finish_quit()
            }
            Message::ShowAbout(show) => {
                self.show_about = show;
                vec![]
            }
            Message::StartAtLoginToggled(enabled) => {
                self.settings.start_at_login = enabled;
                self.start_at_login_error = None;
                self.save_settings();
                if self.options.manage_login_items {
                    vec![Effect::ApplyStartAtLogin(enabled)]
                } else {
                    vec![]
                }
            }
            Message::StartAtLoginApplied(result) => {
                if let Err(e) = &result {
                    tracing::error!(error = %e, "updating login item failed");
                }
                self.start_at_login_error = result.err();
                vec![]
            }
            Message::OpenSettings => self.show(WindowKind::Settings),
            Message::RetryNow => {
                self.send(Command::RetryNow);
                vec![]
            }
            Message::DismissNotice => {
                self.notice = None;
                vec![]
            }
            Message::Connect(owner, msg) => self.on_connect(owner, msg),
            Message::AddAccount => {
                self.settings_flow = Some(Flow::new());
                vec![]
            }
            Message::CancelConnect => {
                self.settings_flow = None;
                vec![]
            }
            Message::ContinueLocal => self.finish_onboarding(false),
            Message::MakeCurrent(id) => {
                self.send(Command::SetCurrentAccount(id));
                vec![]
            }
            Message::AskRemove(id) => {
                self.confirm_remove = id;
                vec![]
            }
            Message::ConfirmRemove(id) => {
                self.confirm_remove = None;
                self.send(Command::RemoveAccount(id));
                vec![]
            }
            Message::RefreshCatalog => {
                self.send(Command::RefreshCatalog);
                vec![]
            }
            Message::SyncEntries => {
                self.send(Command::OfferCatchUp);
                self.show(WindowKind::Main)
            }
            Message::Reconnect(id) => {
                if let Some(a) = self.core_state.accounts.iter().find(|a| a.account.id == id) {
                    self.settings_flow = Some(
                        Flow::for_kind(a.account.kind.clone(), Some(id))
                            .keeping_organization(a.account.identity.organization.clone()),
                    );
                }
                self.show(WindowKind::Settings)
            }
            Message::DefaultSyncMode(id, mode) => {
                self.send(Command::SetDefaultSyncMode(id, mode));
                vec![]
            }
            Message::LocalKindChanged(kind) => {
                self.local_kind = kind;
                vec![]
            }
            Message::LocalNameChanged(name) => {
                self.local_name = name;
                vec![]
            }
            Message::AddLocalItem => {
                let name = std::mem::take(&mut self.local_name);
                if !name.trim().is_empty() {
                    self.send(Command::AddLocalItem {
                        item: self.local_kind,
                        name,
                    });
                }
                vec![]
            }
            Message::CatchUp => {
                self.catch_up_details = false;
                self.send(Command::CatchUp {
                    include_unmatched: self.include_unmatched,
                });
                vec![]
            }
            Message::DismissCatchUp => {
                self.catch_up_details = false;
                self.send(Command::DismissCatchUp);
                vec![]
            }
            Message::CatchUpDetails => {
                self.catch_up_details = true;
                vec![]
            }
            Message::IncludeUnmatched(include) => {
                self.include_unmatched = include;
                vec![]
            }
            Message::StartForm(msg) => {
                self.now = jiff::Timestamp::now();
                if let Some(command) = self.start_form.update(msg, &self.core_state, self.now) {
                    self.send(command);
                }
                vec![]
            }
            Message::Running(ui::running_entry::Msg::Edit) => {
                if let Some(id) = self.core_state.running.as_ref().map(|e| e.id) {
                    self.open_edit(id);
                }
                vec![]
            }
            Message::Running(msg) => {
                self.now = jiff::Timestamp::now();
                if let Some(command) =
                    self.running_view
                        .update(msg, self.core_state.running.as_ref(), self.now)
                {
                    self.send(command);
                }
                vec![]
            }
            Message::History(ui::history::Msg::Edit(id)) => {
                self.open_edit(id);
                vec![]
            }
            Message::History(ui::history::Msg::Delete(id)) => {
                self.confirm_delete = self
                    .core_state
                    .history
                    .iter()
                    .find(|e| e.id == id)
                    .map(|e| (id, tt_core::edit::entry_label(e)));
                vec![]
            }
            Message::ConfirmDelete(yes) => {
                if let (true, Some((id, _))) = (yes, self.confirm_delete.take()) {
                    self.send(Command::Change(Change::Delete(id)));
                }
                vec![]
            }
            Message::Edit(msg) => {
                self.now = jiff::Timestamp::now();
                let Some(dialog) = &mut self.edit else {
                    return vec![];
                };
                match dialog.update(msg, &self.core_state, self.now) {
                    ui::edit_entry::Outcome::Stay => {}
                    ui::edit_entry::Outcome::Send(command) => self.send(command),
                    ui::edit_entry::Outcome::Close(command) => {
                        let dialog = self.edit.take();
                        if let Some(command) = command {
                            // Kept until core answers: a refusal reopens it.
                            self.saved_edit = dialog;
                            self.send(command);
                        }
                    }
                }
                vec![]
            }
            Message::History(msg) => {
                self.now = jiff::Timestamp::now();
                let time = self.options.time_format;
                if let Some(command) = self.history.update(msg, &self.core_state, self.now, time) {
                    self.send(command);
                }
                vec![]
            }
            Message::Tick => {
                self.now = jiff::Timestamp::now();
                // A new day changes the day labels.
                self.history
                    .refresh(&self.core_state, self.now, self.options.time_format);
                vec![]
            }
        }
    }

    /// The connect flows, welcome first; the settings one only while open.
    fn flows(&mut self) -> impl Iterator<Item = &mut Flow> {
        std::iter::once(&mut self.welcome_flow).chain(self.settings_flow.as_mut())
    }

    fn on_connect(&mut self, owner: Owner, msg: connect::Msg) -> Vec<Effect> {
        let providers = &self.core_state.providers;
        let flow = match owner {
            Owner::Welcome => Some(&mut self.welcome_flow),
            Owner::Settings => self.settings_flow.as_mut(),
        };
        let output = flow.map_or(connect::Output::None, |f| f.update(msg, providers));
        match output {
            connect::Output::None => vec![],
            connect::Output::Send(command) => {
                self.send(command);
                vec![]
            }
            connect::Output::OpenUrl(url) => vec![Effect::OpenUrl(url)],
        }
    }

    /// Any exit of the welcome dialog marks onboarding as done; finishing a
    /// connection opens the main window (start form).
    fn finish_onboarding(&mut self, connected: bool) -> Vec<Effect> {
        if !self.settings.onboarding_done {
            self.settings.onboarding_done = true;
            self.save_settings();
        }
        let mut effects = Vec::new();
        if let WindowState::Open(id) = self.windows.welcome {
            effects.extend(self.close_window(id));
        }
        if connected {
            effects.extend(self.show(WindowKind::Main));
        }
        effects
    }

    fn on_core_event(&mut self, event: worker::Event) -> Vec<Effect> {
        match event {
            worker::Event::Ready(tx) => {
                self.core = Some(tx);
                if self.unsaved {
                    self.save_settings();
                }
                if self.lifecycle == Lifecycle::Quitting {
                    return self.stop_core();
                }
                if let WindowState::Open(_) = self.windows.main {
                    self.send(Command::WindowOpened);
                }
                vec![]
            }
            worker::Event::State(state) => {
                // The saved edit was accepted.
                self.saved_edit = None;
                let running = |s: &worker::AppState| s.running.as_ref().map(|e| e.id);
                if running(&state) != running(&self.core_state) {
                    // A half-entered end belonged to the previous entry.
                    self.running_view.reset();
                }
                self.core_state = *state;
                self.now = jiff::Timestamp::now();
                self.start_form.refresh(&self.core_state);
                self.history
                    .refresh(&self.core_state, self.now, self.options.time_format);
                if self.core_state.catch_up.is_none() {
                    self.catch_up_details = false;
                }
                // With an unreadable store the account list is not real.
                if !self.onboarding_checked
                    && self.lifecycle == Lifecycle::Running
                    && self.core_state.store_error.is_none()
                {
                    self.onboarding_checked = true;
                    if onboarding::should_show(
                        self.settings.onboarding_done,
                        !self.core_state.accounts.is_empty(),
                    ) {
                        return self.show(WindowKind::Welcome);
                    }
                }
                vec![]
            }
            worker::Event::SaveFailed(error) => {
                self.save_error = Some(error);
                vec![]
            }
            worker::Event::Verified { kind, result } => {
                let providers = self.core_state.providers.clone();
                // Only a flow waiting for this provider's verification takes it.
                if let Some(flow) = self.flows().find(|f| matches!(&f.step, connect::Step::Credentials { kind: k, verifying: true, .. } if *k == kind)) {
                    flow.verified(&kind, result, &providers);
                }
                vec![]
            }
            worker::Event::AccountSaved(_) => {
                if self.welcome_flow.is_saving() {
                    self.welcome_flow = Flow::new();
                    return self.finish_onboarding(true);
                }
                if self.settings_flow.as_ref().is_some_and(Flow::is_saving) {
                    self.settings_flow = None;
                }
                vec![]
            }
            worker::Event::AccountFailed(message) => {
                if !self.flows().any(|f| f.save_failed(&message)) {
                    self.notice = Some(message);
                }
                vec![]
            }
            worker::Event::Notice(message) => {
                self.notice = Some(message);
                if let Some(dialog) = self.saved_edit.take() {
                    self.edit = Some(dialog);
                }
                vec![]
            }
            worker::Event::EditPreview(preview) => {
                if let Some(dialog) = &mut self.edit {
                    dialog.preview(preview);
                }
                vec![]
            }
            worker::Event::Stopped => {
                self.core = None;
                self.finish_quit()
            }
        }
    }

    fn show(&mut self, kind: WindowKind) -> Vec<Effect> {
        match self.windows.get(kind) {
            _ if self.lifecycle != Lifecycle::Running => vec![],
            WindowState::Closed => {
                self.windows.set(kind, WindowState::Opening);
                vec![Effect::OpenWindow(kind)]
            }
            WindowState::Opening => vec![],
            // A background (dev/test) instance never takes focus.
            WindowState::Open(_) if self.options.background => vec![],
            WindowState::Open(id) => vec![Effect::FocusWindow(id)],
        }
    }

    fn close_window(&mut self, id: window::Id) -> Vec<Effect> {
        let welcome = self.windows.welcome == WindowState::Open(id);
        self.forget_window(id);
        let mut effects = vec![Effect::CloseWindow(id)];
        // Closing the welcome dialog without choosing counts as a choice.
        if welcome && self.lifecycle == Lifecycle::Running {
            effects.extend(self.finish_onboarding(false));
        }
        effects
    }

    fn forget_window(&mut self, id: window::Id) {
        match self.windows.kind_of(id) {
            Some(WindowKind::Main) => {
                self.windows.main = WindowState::Closed;
                self.show_about = false;
                self.send(Command::WindowClosed);
            }
            Some(WindowKind::Settings) => {
                self.windows.settings = WindowState::Closed;
                self.settings_flow = None;
                self.confirm_remove = None;
            }
            Some(WindowKind::Welcome) => {
                self.windows.welcome = WindowState::Closed;
                self.welcome_flow = Flow::new();
            }
            None => {}
        }
    }

    /// The core worker is the only settings writer; changes made before it is
    /// ready are sent once it is.
    fn save_settings(&mut self) {
        self.save_error = None;
        let command = Command::SaveSettings(self.settings.clone());
        self.unsaved = self
            .core
            .as_ref()
            .is_none_or(|tx| tx.send(command).is_err());
    }

    fn quit(&mut self) -> Vec<Effect> {
        if self.lifecycle != Lifecycle::Running {
            return vec![];
        }
        self.lifecycle = Lifecycle::Quitting;
        if let Some(instance) = &self.instance {
            instance.release();
        }
        let mut effects = Vec::new();
        for id in self.windows.open_ids() {
            effects.extend(self.close_window(id));
        }
        effects.push(Effect::StartQuitTimer);
        // Without a core yet, `Ready` stops it.
        if self.core.is_some() {
            effects.extend(self.stop_core());
        }
        effects
    }

    /// Commands run in order, so pending settings writes finish before `Stopped`.
    fn stop_core(&mut self) -> Vec<Effect> {
        if self
            .core
            .as_ref()
            .is_some_and(|tx| tx.send(Command::Quit).is_ok())
        {
            vec![]
        } else {
            self.finish_quit()
        }
    }

    fn finish_quit(&mut self) -> Vec<Effect> {
        if self.lifecycle != Lifecycle::Quitting {
            return vec![];
        }
        self.lifecycle = Lifecycle::Done;
        if self.terminate_pending {
            vec![Effect::ReplyTerminate]
        } else {
            vec![Effect::Exit]
        }
    }

    /// Turns effects into iced tasks.
    pub fn perform(effects: Vec<Effect>) -> Task<Message> {
        Task::batch(effects.into_iter().map(|effect| match effect {
            Effect::OpenWindow(kind) => {
                let (_, open) = window::open(window_settings(kind));
                open.map(move |id| Message::WindowOpened(kind, id))
            }
            Effect::FocusWindow(id) => window::gain_focus(id),
            Effect::CloseWindow(id) => window::close(id),
            Effect::DetectTheme => Task::perform(
                async {
                    tokio::task::spawn_blocking(theme::detect)
                        .await
                        .unwrap_or(Theme::Light)
                },
                Message::OsThemeDetected,
            ),
            Effect::ReturnFocus => {
                #[cfg(target_os = "macos")]
                tt_platform::macos::restore_frontmost_app();
                Task::none()
            }
            Effect::StartQuitTimer => {
                Task::perform(tokio::time::sleep(QUIT_TIMEOUT), |()| Message::QuitTimedOut)
            }
            Effect::Exit => iced::exit(),
            Effect::ReplyTerminate => {
                // AppKit exits the process inside this call; `run` never returns.
                tracing::info!("exiting");
                crate::logging::flush();
                #[cfg(target_os = "macos")]
                tt_platform::macos::reply_to_terminate();
                Task::none()
            }
            Effect::ApplyStartAtLogin(enabled) => {
                Task::perform(apply_start_at_login(enabled), Message::StartAtLoginApplied)
            }
            Effect::OpenUrl(url) => {
                if let Err(e) = open::that_detached(&url) {
                    tracing::warn!(%url, error = %e, "opening link failed");
                }
                Task::none()
            }
        }))
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let core = Subscription::run_with(self.core_config.clone(), |config| {
            worker::run(config.clone())
        })
        .map(Message::Core);
        let windows = [
            window::close_requests().map(Message::CloseRequested),
            window::close_events().map(Message::WindowClosed),
            window::events().filter_map(|(_, event)| {
                matches!(event, window::Event::Focused).then_some(Message::WindowFocused)
            }),
        ];
        // On macOS Cmd+Q belongs to the app menu and arrives as `TerminateRequested`.
        #[cfg(not(target_os = "macos"))]
        let keys = Some(iced::keyboard::listen().filter_map(quit_shortcut));
        #[cfg(target_os = "macos")]
        let keys = None;
        let main_open = matches!(self.windows.main, WindowState::Open(_));
        // Every second for the elapsed time; otherwise every minute for "now"
        // and the day labels.
        let every = if self.core_state.running.is_some() {
            1
        } else {
            60
        };
        let tick =
            main_open.then(|| iced::time::every(Duration::from_secs(every)).map(|_| Message::Tick));
        Subscription::batch([core].into_iter().chain(windows).chain(keys).chain(tick))
    }

    pub fn view(&self, window: window::Id) -> Element<'_, Message> {
        match self.windows.kind_of(window) {
            Some(WindowKind::Settings) => ui::settings::window(&ui::settings::SettingsView {
                settings: &self.settings,
                start_at_login_error: self.start_at_login_error.as_deref(),
                save_error: self.save_error.as_deref(),
                core: &self.core_state,
                flow: self.settings_flow.as_ref(),
                confirm_remove: self.confirm_remove,
                local_kind: self.local_kind,
                local_name: &self.local_name,
                notice: self.notice.as_deref(),
            }),
            Some(WindowKind::Welcome) => {
                ui::welcome::window(&self.welcome_flow, &self.core_state.providers)
            }
            Some(WindowKind::Main) | None => ui::main_window(&ui::MainView {
                core: &self.core_state,
                show_about: self.show_about,
                catch_up_details: self.catch_up_details,
                include_unmatched: self.include_unmatched,
                notice: self.notice.as_deref(),
                start_form: &self.start_form,
                running_view: &self.running_view,
                history: &self.history,
                edit: self.edit.as_ref(),
                confirm_delete: self
                    .confirm_delete
                    .as_ref()
                    .map(|(_, label)| label.as_str()),
                now: self.now,
                time: self.options.time_format,
            }),
        }
    }

    pub fn title(&self, window: window::Id) -> String {
        match self.windows.kind_of(window) {
            Some(WindowKind::Settings) => format!("Settings — {}", ui::APP_NAME),
            Some(WindowKind::Welcome) => format!("Welcome — {}", ui::APP_NAME),
            _ => ui::APP_NAME.to_owned(),
        }
    }
}

fn window_settings(kind: WindowKind) -> window::Settings {
    let (size, min) = match kind {
        WindowKind::Main => (Size::new(520.0, 560.0), Size::new(400.0, 420.0)),
        WindowKind::Settings => (Size::new(560.0, 600.0), Size::new(420.0, 360.0)),
        WindowKind::Welcome => (Size::new(520.0, 480.0), Size::new(400.0, 320.0)),
    };
    window::Settings {
        size,
        min_size: Some(min),
        exit_on_close_request: false,
        ..window::Settings::default()
    }
}

async fn apply_start_at_login(enabled: bool) -> Result<(), String> {
    tokio::task::spawn_blocking(move || crate::reconcile_start_at_login(enabled))
        .await
        .map_err(|e| e.to_string())?
        .map(drop)
        .map_err(|e| e.to_string())
}

#[cfg(not(target_os = "macos"))]
fn quit_shortcut(event: iced::keyboard::Event) -> Option<Message> {
    match event {
        iced::keyboard::Event::KeyPressed {
            key,
            physical_key,
            modifiers,
            ..
        } if is_quit_shortcut(&key, physical_key, modifiers) => Some(Message::Quit),
        _ => None,
    }
}

/// Ctrl+Q (Windows, Linux); with a non-Latin layout, the key at the Q position.
pub fn is_quit_shortcut(
    key: &iced::keyboard::Key,
    physical_key: iced::keyboard::key::Physical,
    modifiers: iced::keyboard::Modifiers,
) -> bool {
    modifiers == iced::keyboard::Modifiers::CTRL
        && key
            .to_latin(physical_key)
            .is_some_and(|c| c.eq_ignore_ascii_case(&'q'))
}

#[cfg(test)]
mod tests;
