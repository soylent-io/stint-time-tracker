//! Application state and lifecycle (`iced::daemon`).
//!
//! `update` returns [`Effect`]s instead of iced tasks so lifecycle decisions are
//! unit-testable; [`App::perform`] turns them into tasks.

use std::sync::Arc;
use std::time::Duration;

use iced::widget::Widget as _;
use iced::{Element, Size, Subscription, Task, Theme, window};
use tokio::sync::mpsc::UnboundedSender;
use tt_core::clock::SystemClock;
use tt_core::model::{AccountId, BreakType, EntryId, SyncMode};
use tt_core::onboarding;
use tt_core::os::Os;
use tt_core::registry::ProviderRegistry;
use tt_core::secrets::KeyringSecrets;
use tt_core::settings::{Settings, SettingsStore, ThemePreference};
use tt_core::worker::{self, AppState, Change, Command, CoreConfig};
use tt_platform::background::ExtraTime;
use tt_platform::notify::{self, Permission};
use tt_platform::single_instance::InstanceHandle;
use tt_platform::tray::{Recorder, Status, StatusChange, Tray, TrayEvent, TrayMenu, Unavailable};
use tt_platform::update::{AfterQuit, InstallKind, Installed};

use crate::tray::MenuAction;
use crate::ui::connect::{self, Flow};
use crate::{status, theme, tray, ui};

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
    /// "You were away" prompt.
    Idle,
    About,
    /// Month summary.
    Month,
    /// App updates (desktop).
    Update,
}

impl WindowKind {
    pub const ALL: [Self; 7] = [
        Self::Main,
        Self::Settings,
        Self::Welcome,
        Self::Idle,
        Self::About,
        Self::Month,
        Self::Update,
    ];

    /// For window titles and the header of a mobile screen.
    pub fn name(self) -> &'static str {
        match self {
            Self::Main => ui::APP_NAME,
            Self::Settings => "Settings",
            Self::Welcome => "Welcome",
            Self::Idle => "Away",
            Self::About => "About",
            Self::Month => ui::month::NAME,
            Self::Update => "Update",
        }
    }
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
    /// Close this kind of window if it is open, never quitting (the About
    /// window's Close; single-instance `close-window` request for the main
    /// window).
    CloseKind(WindowKind),
    WindowClosed(window::Id),
    WindowFocused(window::Id),
    /// macOS.
    WindowUnfocused(window::Id),
    TimeFormatDetected(ui::TimeFormat),
    /// Windows: the window's DPI changed.
    WindowRescaled(window::Id),
    OsThemeDetected(Theme),
    ThemeChanged(ThemePreference),
    /// The working day's length for the goal (experimental).
    WorkDayChanged(tt_core::month::WorkDay),
    Quit,
    QuitTimedOut,
    /// Open or close the Start view in the main window's top row.
    ShowStart(bool),
    /// Re-fetch the loaded history.
    Refresh,
    StartForm(ui::start_form::Msg),
    Running(ui::running_entry::Msg),
    History(ui::history::Msg),
    /// The in-place editor of a history row or the running entry.
    Inline(ui::inline_edit::Msg),
    /// Answer to "Delete this entry?".
    ConfirmDelete(bool),
    /// Every minute while the main or month window is open and nothing runs.
    Tick,
    StartAtLoginToggled(bool),
    MenuBarOnlyToggled(bool),
    StatusSetting(StatusSetting, bool),
    /// A status tick (window and tray) while an entry runs or a Pomodoro
    /// phase counts down, aligned to the entry start or the phase end.
    StatusTick(jiff::Timestamp),
    /// Create the tray icon; sent once, right after boot (the event loop runs).
    CreateTray,
    /// Input idle time read at a time.
    IdleRead(jiff::Timestamp, Result<std::time::Duration, String>),
    /// The idle source opened for the threshold, or why there is none.
    IdleSource(Result<idle::SharedSource, String>),
    /// Sleep, wake, lock or unlock, with when it happened.
    Session(tt_platform::idle::SessionEvent, jiff::Timestamp),
    IdlePrompt(ui::idle_prompt::Msg),
    IdleThreshold(u32),
    /// A trigger's at-event and on-return settings.
    AwayAction(tt_core::idle::Trigger, tt_core::idle::AwayAction),
    /// "Use breaks".
    UseBreaks(bool),
    /// "Record idle time as break".
    IdleAsBreak(bool),
    /// The running break may have reached its planned duration.
    BreakDue,
    Pomodoro(ui::pomodoro::Msg),
    /// The current Pomodoro phase may have ended.
    PomodoroDue,
    /// Mobile: the app left the screen.
    Suspended,
    /// Mobile: the app is back on the screen.
    Resumed,
    /// Mobile: whether notifications are allowed.
    Notifications(Permission),
    Tray(TrayEvent),
    StartAtLoginApplied(Result<(), String>),
    OpenSettings,
    /// Open (or focus) the month window.
    OpenMonth,
    /// Open (or focus) the About window.
    OpenAbout,
    /// "Check for Updates…" in the macOS app menu and Settings.
    CheckForUpdates,
    /// An automatic check may be due.
    UpdateTick,
    UpdateChecked(Box<Result<Checked, String>>),
    Update(ui::update::Msg),
    /// Percent of the download.
    UpdateProgress(u8),
    UpdateDownloaded(Result<std::path::PathBuf, String>),
    UpdateInstalled(Result<Installed, String>),
    AutoUpdateCheck(bool),
    /// Connection status clicked: check now and push pending changes.
    RetryNow,
    DismissNotice,
    // Accounts and onboarding.
    Connect(Owner, connect::Msg),
    AddAccount,
    CancelConnect,
    /// A pick in the account selector of the welcome dialog or Settings.
    ChooseAccount(Owner, ui::settings::AccountChoice),
    AskRemove(Option<AccountId>),
    ConfirmRemove(AccountId),
    /// Ask the catch-up question for the current account.
    SyncEntries,
    /// Re-enter credentials for an account that needs attention.
    Reconnect(AccountId),
    DefaultSyncMode(AccountId, SyncMode),
    LocalCatalog(ui::local_catalog::Msg),
    // Catch-up question.
    CatchUp,
    DismissCatchUp,
    CatchUpDetails,
    IncludeUnmatched(bool),
}

/// Side effects requested by [`App::update`].
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    OpenWindow(WindowKind),
    FocusWindow(window::Id),
    CloseWindow(window::Id),
    /// A window sized to its content whose content grew.
    ResizeWindow(window::Id, Size),
    /// Windows: give the window the exe's icon at its current DPI (once open, and
    /// when its DPI changes).
    SetWindowIcon(window::Id),
    DetectTheme,
    /// Read the clock setting; answered by `TimeFormatDetected`.
    DetectTimeFormat,
    /// Background launch: give focus back to the previously active app.
    ReturnFocus,
    StartQuitTimer,
    /// End the process (event loop exit).
    Exit,
    /// macOS: allow the pending `applicationShouldTerminate:`.
    ReplyTerminate,
    ApplyStartAtLogin(bool),
    OpenUrl(String),
    CheckForUpdates,
    DownloadUpdate(Update),
    /// Install the downloaded file.
    InstallUpdate(InstallKind, std::path::PathBuf),
    /// Start the installer or the new version; the process ends next.
    StartAfterQuit(AfterQuit),
    /// Deliver [`Message::CreateTray`] once the event loop runs.
    CreateTray,
    /// Open the input idle source for this threshold.
    OpenIdleSource(std::time::Duration),
    /// Remember when idle time was last read, for gaps across restarts.
    RecordTick(std::path::PathBuf, jiff::Timestamp),
    Notify {
        title: String,
        body: String,
    },
    /// Mobile: these notices are to come; they replace the ones before.
    ScheduleNotices(Vec<(jiff::Timestamp, tt_core::Notice)>),
    /// Mobile: read whether notifications are allowed; `asked` before.
    CheckNotifications {
        asked: bool,
    },
    AskNotifications,
    /// Mobile: write [`Deps::phone_state_file`].
    SavePhoneState,
    /// iOS: keep the app running after the user left it, or no longer.
    ExtraTime(bool),
    /// Focus the input with this id (an in-place editor just opened).
    Focus(&'static str),
    /// Scroll the input with this id into view.
    Reveal(&'static str),
    /// macOS: show or hide the Dock icon; `activate` brings the app to front.
    SetDockIcon {
        visible: bool,
        activate: bool,
    },
}

impl From<tt_core::Notice> for Effect {
    fn from(n: tt_core::Notice) -> Self {
        Self::Notify {
            title: n.title,
            body: n.body,
        }
    }
}

/// State of one window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowState {
    Closed,
    /// Requested; the id once the window is being created.
    Opening(Option<window::Id>),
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
    idle: WindowState,
    about: WindowState,
    month: WindowState,
    update: WindowState,
}

impl Windows {
    fn get(&self, kind: WindowKind) -> WindowState {
        match kind {
            WindowKind::Main => self.main,
            WindowKind::Settings => self.settings,
            WindowKind::Welcome => self.welcome,
            WindowKind::Idle => self.idle,
            WindowKind::About => self.about,
            WindowKind::Month => self.month,
            WindowKind::Update => self.update,
        }
    }

    fn set(&mut self, kind: WindowKind, state: WindowState) {
        match kind {
            WindowKind::Main => self.main = state,
            WindowKind::Settings => self.settings = state,
            WindowKind::Welcome => self.welcome = state,
            WindowKind::Idle => self.idle = state,
            WindowKind::About => self.about = state,
            WindowKind::Month => self.month = state,
            WindowKind::Update => self.update = state,
        }
    }

    /// The kind of an open window, or of one still being created (so its
    /// first frame already shows its own view and title).
    fn kind_of(&self, id: window::Id) -> Option<WindowKind> {
        WindowKind::ALL.into_iter().find(|k| {
            matches!(self.get(*k), WindowState::Open(i) | WindowState::Opening(Some(i)) if i == id)
        })
    }

    /// A window is open or opening.
    fn any(&self) -> bool {
        WindowKind::ALL
            .iter()
            .any(|k| self.get(*k) != WindowState::Closed)
    }

    fn open_ids(&self) -> Vec<window::Id> {
        WindowKind::ALL
            .into_iter()
            .filter_map(|k| match self.get(k) {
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

/// Settings for the text next to the tray icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusSetting {
    ShowTime,
    ShowSeconds,
    ShowProject,
}

/// Creates the tray icon; called on the main thread after boot.
pub type TrayFactory = Box<dyn FnOnce() -> Result<Box<dyn Tray>, Unavailable>>;

enum TrayState {
    /// Not created yet (before the first post-boot message).
    Pending(TrayFactory),
    Present(Box<dyn Tray>),
    Absent(Unavailable),
    /// No tray on this platform, or dropped at quit, which removes the icon.
    None,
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
    /// `None` where the platform has no tray.
    pub tray: Option<TrayFactory>,
    /// Whose platform rules to follow (tests pick one).
    pub os: Os,
    /// Where the last idle reading is kept across restarts.
    pub idle_tick_file: Option<std::path::PathBuf>,
    /// Mobile: what is kept while the system may end the app.
    pub phone_state_file: Option<std::path::PathBuf>,
    /// Keeps sleep/lock events coming.
    pub session_watch: Option<tt_platform::idle::SessionWatch>,
    /// `None` on mobile.
    pub updates: Option<Arc<dyn Updates>>,
}

impl Deps {
    /// Default settings and options; an in-memory store, no providers, no
    /// credential store and a recording tray (tests).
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
            tray: Some(Box::new(|| Ok(Box::new(Recorder::default())))),
            os: Os::current(),
            idle_tick_file: None,
            phone_state_file: None,
            session_watch: None,
            updates: None,
        }
    }
}

#[allow(clippy::struct_excessive_bools)] // independent flags
pub struct App {
    windows: Windows,
    /// Mobile: the screens over the main one, topmost last.
    screens: Vec<WindowKind>,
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
    /// The Start view shows in the main window's top row.
    start_open: bool,
    /// Detected OS theme; `None` until detected.
    os_theme: Option<Theme>,
    options: Options,
    instance: Option<InstanceHandle>,
    /// The onboarding decision was made (first state from core).
    onboarding_checked: bool,
    welcome_flow: Flow,
    /// "Add new…" was picked in the welcome dialog: the provider drop-down shows.
    welcome_adding: bool,
    /// "Add account" or re-enter credentials in settings.
    settings_flow: Option<Flow>,
    confirm_remove: Option<AccountId>,
    catch_up_details: bool,
    include_unmatched: bool,
    local_catalog: ui::local_catalog::LocalCatalog,
    notice: Option<String>,
    start_form: ui::start_form::StartForm,
    running_view: ui::running_entry::RunningView,
    history: ui::history::HistoryView,
    /// The open in-place editor.
    inline: Option<ui::inline_edit::InlineEdit>,
    /// Serial of the last opened in-place editor.
    inline_serial: u64,
    /// A saved in-place edit until core accepts it; a refusal reopens it.
    saved: Option<ui::inline_edit::InlineEdit>,
    /// The running entry's label color, from the last snapshot.
    running_color: Option<tt_core::model::Rgb>,
    /// The entry the delete question is about, with its label.
    confirm_delete: Option<tt_core::model::TimeEntry>,
    /// Wall clock for the views (elapsed time, "now"); updated by ticks and
    /// state snapshots.
    pub(crate) now: jiff::Timestamp,
    tray: TrayState,
    /// The menu and status last given to the tray.
    tray_menu: Option<TrayMenu>,
    tray_status: Option<Status>,
    /// Bumped on every state snapshot; restarts the status ticker so it
    /// re-aligns after sleep or clock changes.
    snapshots: u64,
    /// macOS: Dock icon state last applied; `None` before the first change.
    dock_icon: Option<bool>,
    origins: focus::Origins,
    os: Os,
    idle: tt_core::idle::Machine,
    idle_prompt: Option<ui::idle_prompt::Prompt>,
    /// `None` until opened.
    idle_source: Option<Result<idle::SharedSource, String>>,
    /// When the tick file was last written.
    tick_written: Option<jiff::Timestamp>,
    idle_tick_file: Option<std::path::PathBuf>,
    _session_watch: Option<tt_platform::idle::SessionWatch>,
    /// One notice when a break runs past its planned duration.
    overrun: tt_core::breaks::Overrun,
    /// Ends with the app, except on mobile (see [`background::Background`]).
    pomodoro: tt_core::pomodoro::Pomodoro,
    background: background::Background,
    update: update::State,
}

impl App {
    pub fn new(deps: Deps) -> Self {
        let background = background::Background::new(deps.phone_state_file);
        Self {
            windows: Windows {
                main: WindowState::Closed,
                settings: WindowState::Closed,
                welcome: WindowState::Closed,
                idle: WindowState::Closed,
                about: WindowState::Closed,
                month: WindowState::Closed,
                update: WindowState::Closed,
            },
            screens: vec![],
            lifecycle: Lifecycle::Running,
            terminate_pending: false,
            core: None,
            core_state: AppState::default(),
            core_config: deps.core,
            settings: deps.settings,
            unsaved: false,
            start_at_login_error: None,
            save_error: None,
            start_open: false,
            os_theme: None,
            options: deps.options,
            instance: deps.instance,
            onboarding_checked: false,
            welcome_flow: Flow::new(),
            welcome_adding: false,
            settings_flow: None,
            confirm_remove: None,
            catch_up_details: false,
            include_unmatched: true,
            local_catalog: ui::local_catalog::LocalCatalog::default(),
            notice: None,
            start_form: ui::start_form::StartForm::default(),
            running_view: ui::running_entry::RunningView::default(),
            history: ui::history::HistoryView::default(),
            inline: None,
            inline_serial: 0,
            saved: None,
            running_color: None,
            confirm_delete: None,
            now: jiff::Timestamp::now(),
            tray: deps.tray.map_or(TrayState::None, TrayState::Pending),
            tray_menu: None,
            tray_status: None,
            snapshots: 0,
            dock_icon: None,
            origins: focus::Origins::default(),
            os: deps.os,
            idle: tt_core::idle::Machine::new(
                deps.idle_tick_file.as_deref().and_then(idle::read_tick),
            ),
            idle_prompt: None,
            idle_source: None,
            tick_written: None,
            idle_tick_file: deps.idle_tick_file,
            _session_watch: deps.session_watch,
            overrun: tt_core::breaks::Overrun::default(),
            pomodoro: background.pomodoro(),
            background,
            update: update::State::new(deps.updates),
        }
    }

    /// Initial state plus the effects of launching: create the tray, open the
    /// main window (on macOS in menu-bar-only mode, only if there is no tray)
    /// and reconcile the login item with the settings. Mobile only opens the
    /// window.
    pub fn boot(deps: Deps) -> (Self, Vec<Effect>) {
        let mut app = Self::new(deps);
        let mut effects = vec![];
        if matches!(app.tray, TrayState::Pending(_)) {
            effects.push(Effect::CreateTray);
        }
        effects.extend(app.open_idle_source());
        effects.extend(app.on_phone_start());
        if !app.menu_bar_only() {
            effects.extend(app.show(WindowKind::Main));
        }
        if app.options.manage_login_items {
            effects.push(Effect::ApplyStartAtLogin(app.settings.start_at_login));
        }
        (app, effects)
    }

    /// Mobile has no idle detection.
    fn open_idle_source(&self) -> Option<Effect> {
        (!self.os.is_mobile()).then(|| Effect::OpenIdleSource(self.idle_threshold()))
    }

    pub fn window(&self) -> WindowState {
        self.windows.main
    }

    /// The main window opened or is back on the screen.
    fn on_main_shown(&mut self) {
        self.now = jiff::Timestamp::now();
        // The day may have changed meanwhile; core sends no state for that.
        self.refresh_history();
        self.send(Command::WindowOpened);
    }

    /// The month window or screen opened.
    fn on_month_shown(&mut self) {
        self.now = jiff::Timestamp::now();
        self.send(Command::MonthOpened);
    }

    /// The month summary is open, as a window or (mobile) a screen.
    fn month_shown(&self) -> bool {
        matches!(self.windows.month, WindowState::Open(_))
            || self.screens.contains(&WindowKind::Month)
    }

    /// Break types to offer: none unless "Use breaks" is on.
    pub(crate) fn break_types(&self) -> Vec<BreakType> {
        if self.settings.use_breaks {
            tt_core::breaks::available(&self.core_state.capabilities, &self.core_state.catalog)
        } else {
            Vec::new()
        }
    }

    /// The notice for a break that reached its planned duration, once (only
    /// with "Use breaks" on).
    fn check_overrun(&mut self) -> Vec<Effect> {
        if !self.settings.use_breaks || !self.may_act() {
            return vec![];
        }
        self.overrun
            .check(
                self.core_state.running.as_ref(),
                &self.core_state.catalog.break_types,
                jiff::Timestamp::now(),
            )
            .filter(|(due, _)| !self.passed_away(*due))
            .map(|(_, notice)| Effect::from(notice))
            .into_iter()
            .collect()
    }

    /// The same notice before it is due, and when that is.
    fn break_notice(&self) -> Option<(jiff::Timestamp, tt_core::Notice)> {
        let state = &self.core_state;
        self.settings
            .use_breaks
            .then(|| {
                self.overrun
                    .upcoming(state.running.as_ref(), &state.catalog.break_types)
            })
            .flatten()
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

    /// macOS "Menu bar only" is in effect.
    fn menu_bar_only(&self) -> bool {
        self.os == Os::MacOs && self.settings.menu_bar_only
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

    /// The running or a listed entry.
    fn entry(&self, id: EntryId) -> Option<&tt_core::model::TimeEntry> {
        self.core_state
            .running
            .iter()
            .chain(self.core_state.history.iter())
            .find(|e| e.id == id)
    }

    /// The in-place editor: open a value of an entry, edit, save or close.
    fn on_inline(&mut self, msg: ui::inline_edit::Msg) -> Vec<Effect> {
        use ui::inline_edit::{InlineEdit, Msg};
        self.now = jiff::Timestamp::now();
        let outcome = match msg {
            Msg::Open(id, target) => {
                let Some(entry) = self.entry(id).cloned() else {
                    return vec![];
                };
                self.inline_serial += 1;
                let edit = InlineEdit::open(self.inline_serial, entry, target, &self.core_state);
                return self.show_inline(edit);
            }
            Msg::Cancel(serial) => {
                if self
                    .inline
                    .as_ref()
                    .is_some_and(|e| e.dismissal.serial == serial)
                {
                    self.inline = None;
                }
                return vec![];
            }
            msg => match &mut self.inline {
                Some(edit) => edit.update(msg, &self.core_state, self.now),
                None => return vec![],
            },
        };
        self.on_inline_outcome(outcome)
    }

    fn on_inline_outcome(&mut self, outcome: ui::inline_edit::Outcome) -> Vec<Effect> {
        use ui::inline_edit::Outcome;
        match outcome {
            Outcome::Stay => {}
            Outcome::Send(command) => self.send(command),
            Outcome::Focus(id) => return vec![Effect::Focus(id)],
            Outcome::Reveal(id) => return vec![Effect::Reveal(id)],
            Outcome::Close => self.inline = None,
            Outcome::Save(command) => {
                // Kept until core answers: a refusal reopens it.
                self.saved = self.inline.take();
                self.send(command);
            }
        }
        vec![]
    }

    /// A dialog or, on mobile, a screen covers the main window's content.
    fn main_covered(&self) -> bool {
        !self.screens.is_empty()
            || self.confirm_delete.is_some()
            || self.core_state.catch_up.is_some()
    }

    fn send(&mut self, command: Command) {
        if let Some(tx) = &self.core
            && tx.send(command).is_err()
        {
            tracing::warn!("core worker is gone");
        }
    }

    pub fn update(&mut self, message: Message) -> Vec<Effect> {
        tracing::debug!(?message, "update");
        let mut effects = self.handle(message);
        effects.extend(self.restart_if_ready());
        if self.main_covered() {
            // The rows are covered: no editor stays open under it.
            self.inline = None;
            self.start_form.close_value();
        }
        // The Dock icon goes first, so a window opened next can take focus.
        let mut all = self.dock_icon_effects();
        all.extend(effects);
        all.extend(self.background_effects());
        all
    }

    #[allow(clippy::too_many_lines)] // one arm per message
    fn handle(&mut self, message: Message) -> Vec<Effect> {
        match message {
            Message::Core(event) => self.on_core_event(event),
            Message::Activate | Message::Reopen => self.show(WindowKind::Main),
            Message::TerminateRequested => {
                self.terminate_pending = true;
                if self.lifecycle == Lifecycle::Done {
                    vec![Effect::ReplyTerminate]
                } else {
                    self.quit_by_user()
                }
            }
            Message::WindowOpened(_, id) if self.lifecycle != Lifecycle::Running => {
                vec![Effect::CloseWindow(id)]
            }
            Message::WindowOpened(kind, id) => {
                self.windows.set(kind, WindowState::Open(id));
                if kind == WindowKind::Main {
                    self.on_main_shown();
                }
                if kind == WindowKind::Month {
                    self.on_month_shown();
                }
                let mut effects = vec![Effect::SetWindowIcon(id)];
                effects.extend(self.detect_theme());
                if kind == WindowKind::Main && self.start_open {
                    effects.push(Effect::Focus(ui::start_form::DESCRIPTION_ID));
                }
                if self.options.background {
                    effects.push(Effect::ReturnFocus);
                } else if self.os == Os::MacOs && kind != WindowKind::Idle {
                    // Opened from the menu bar, it is behind the active app. The
                    // away prompt opens by itself and takes no focus.
                    effects.push(Effect::FocusWindow(id));
                }
                effects
            }
            Message::CloseRequested(id) => self.close_window(id),
            Message::CloseKind(kind) => self.close_kind(kind),
            Message::WindowClosed(id) => self.forget_window(id, true),
            Message::WindowFocused(id) => {
                self.origins.focused(id);
                self.on_focused()
            }
            Message::WindowUnfocused(id) => {
                self.origins.unfocused(id);
                vec![]
            }
            Message::Suspended => self.on_suspended(),
            Message::Resumed => self.on_resumed(),
            Message::Notifications(permission) => {
                self.background.notifications = permission;
                vec![]
            }
            Message::TimeFormatDetected(time_format) => {
                self.options.time_format = time_format;
                self.refresh_history();
                vec![]
            }
            Message::WindowRescaled(id) => vec![Effect::SetWindowIcon(id)],
            Message::OsThemeDetected(theme) => {
                self.os_theme = Some(theme);
                vec![]
            }
            Message::ThemeChanged(preference) => {
                self.settings.theme = preference;
                self.save_settings();
                self.detect_theme()
            }
            Message::WorkDayChanged(length) => {
                self.settings.experimental.work_day_hours = length;
                self.save_settings();
                vec![]
            }
            Message::Quit => self.quit_by_user(),
            Message::QuitTimedOut => {
                if self.lifecycle == Lifecycle::Quitting {
                    tracing::warn!("core worker did not stop in time; exiting anyway");
                }
                self.finish_quit()
            }
            Message::ShowStart(true) => self.open_start(),
            Message::ShowStart(false) => {
                self.start_open = false;
                vec![]
            }
            Message::Refresh => {
                self.send(Command::Refresh);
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
            Message::MenuBarOnlyToggled(on) => {
                self.settings.menu_bar_only = on;
                self.save_settings();
                vec![]
            }
            Message::StatusSetting(setting, on) => {
                let field = match setting {
                    StatusSetting::ShowTime => &mut self.settings.show_time,
                    StatusSetting::ShowSeconds => &mut self.settings.show_seconds,
                    StatusSetting::ShowProject => &mut self.settings.show_project,
                };
                *field = on;
                self.save_settings();
                self.refresh_status();
                vec![]
            }
            Message::StatusTick(now) => {
                self.now = now;
                // Without a running entry the minute `Tick` covers history.
                if self.main_shown() && self.core_state.running.is_some() {
                    self.refresh_history();
                }
                self.refresh_status();
                vec![]
            }
            Message::CreateTray => self.create_tray(),
            Message::IdleRead(at, read) => self.on_idle_read(at, read),
            Message::IdleSource(opened) => self.on_idle_source(opened),
            Message::Session(event, at) => self.on_session(event, at),
            Message::IdlePrompt(msg) => self.on_idle_prompt(msg),
            Message::IdleThreshold(minutes) => {
                self.settings.idle.threshold_minutes = minutes;
                self.save_settings();
                // Wayland's source is created for a threshold.
                self.open_idle_source().into_iter().collect()
            }
            Message::AwayAction(trigger, action) => {
                *self.settings.idle.action_mut(trigger) = action;
                self.save_settings();
                vec![]
            }
            Message::UseBreaks(on) => {
                self.settings.use_breaks = on;
                self.save_settings();
                self.refresh_tray();
                vec![]
            }
            Message::IdleAsBreak(on) => {
                self.settings.idle.record_as_break = on;
                self.save_settings();
                vec![]
            }
            Message::BreakDue => self.check_overrun(),
            Message::Pomodoro(msg) => self.on_pomodoro(msg),
            Message::PomodoroDue => self.pomodoro_due(),
            Message::Tray(event) => self.on_tray(&event),
            Message::StartAtLoginApplied(result) => {
                if let Err(e) = &result {
                    tracing::error!(error = %e, "updating login item failed");
                }
                self.start_at_login_error = result.err();
                vec![]
            }
            Message::OpenSettings => self.show(WindowKind::Settings),
            Message::OpenMonth => self.show(WindowKind::Month),
            Message::OpenAbout => self.show(WindowKind::About),
            Message::CheckForUpdates => self.check_for_updates(),
            Message::UpdateTick => self.on_update_tick(),
            Message::UpdateChecked(checked) => self.on_update_checked(*checked),
            Message::Update(msg) => self.on_update(msg),
            Message::UpdateProgress(percent) => {
                self.on_update_progress(percent);
                vec![]
            }
            Message::UpdateDownloaded(file) => self.on_update_downloaded(file),
            Message::UpdateInstalled(installed) => self.on_update_installed(installed),
            Message::AutoUpdateCheck(on) => {
                self.settings.auto_update_check = on;
                self.save_settings();
                vec![]
            }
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
            Message::ChooseAccount(owner, choice) => {
                use ui::settings::AccountChoice;
                // Picking the selected one again would re-activate it.
                let current = self.core_state.current;
                match (owner, choice) {
                    (Owner::Welcome, AccountChoice::AddNew) => {
                        self.welcome_adding = true;
                        vec![]
                    }
                    (Owner::Settings, AccountChoice::AddNew) => self.handle(Message::AddAccount),
                    (Owner::Welcome, AccountChoice::Local) => self.finish_onboarding(false),
                    (Owner::Settings, AccountChoice::Local) => {
                        if current.is_some() {
                            self.send(Command::SetCurrentAccount(None));
                        }
                        vec![]
                    }
                    (owner, AccountChoice::Account(id, _)) => {
                        if current != Some(id) {
                            self.send(Command::SetCurrentAccount(Some(id)));
                        }
                        if owner == Owner::Welcome {
                            self.finish_onboarding(false)
                        } else {
                            vec![]
                        }
                    }
                }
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
            Message::LocalCatalog(msg) => {
                match self.local_catalog.update(msg, &self.core_state.catalog) {
                    ui::local_catalog::Outcome::Stay => vec![],
                    ui::local_catalog::Outcome::Focus(id) => vec![Effect::Focus(id)],
                    ui::local_catalog::Outcome::Send(command) => {
                        self.send(*command);
                        vec![]
                    }
                }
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
                let pomodoro = msg == ui::start_form::Msg::StartPomodoro;
                match self.start_form.update(msg, &self.core_state, self.now) {
                    ui::start_form::Outcome::Close => {
                        self.start_open = false;
                        vec![]
                    }
                    ui::start_form::Outcome::Send(command) => {
                        self.send(command);
                        self.start_open = false;
                        if pomodoro {
                            self.start_pomodoro()
                        } else {
                            vec![]
                        }
                    }
                    ui::start_form::Outcome::Focus(id) => vec![Effect::Focus(id)],
                    ui::start_form::Outcome::Reveal(id) => vec![Effect::Reveal(id)],
                    ui::start_form::Outcome::Stay => vec![],
                }
            }
            Message::Running(ui::running_entry::Msg::Inline(msg))
            | Message::History(ui::history::Msg::Inline(msg))
            | Message::Inline(msg) => self.on_inline(msg),
            Message::Running(ui::running_entry::Msg::Explain(reason))
            | Message::History(ui::history::Msg::Explain(reason)) => {
                self.notice = Some(reason);
                vec![]
            }
            Message::Running(msg) => {
                self.now = jiff::Timestamp::now();
                let mut effects = vec![];
                if let Some(command) =
                    self.running_view
                        .update(msg, self.core_state.running.as_ref(), self.now)
                {
                    effects.extend(self.ask_for_break(&command));
                    self.send(command);
                }
                effects
            }
            Message::History(ui::history::Msg::Delete(id)) => {
                self.confirm_delete = self.entry(id).cloned();
                vec![]
            }
            Message::ConfirmDelete(yes) => {
                if let (true, Some(entry)) = (yes, self.confirm_delete.take()) {
                    self.send(Command::Change(Change::Delete(entry.id)));
                }
                vec![]
            }
            Message::History(msg) => {
                self.now = jiff::Timestamp::now();
                let time = self.options.time_format;
                if let Some(command) = self.history.update(&msg, &self.core_state, self.now, time) {
                    self.send(command);
                }
                vec![]
            }
            Message::Tick => {
                self.now = jiff::Timestamp::now();
                // A new day changes the day labels.
                self.refresh_history();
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
    /// connection opens the main window with the Start view.
    fn finish_onboarding(&mut self, connected: bool) -> Vec<Effect> {
        self.welcome_adding = false;
        if !self.settings.onboarding_done {
            self.settings.onboarding_done = true;
            self.save_settings();
        }
        let mut effects = self.close_kind(WindowKind::Welcome);
        if connected {
            effects.extend(self.open_start());
        }
        effects
    }

    /// Shows the main window with the Start view open (afresh unless it
    /// already was), its description focused.
    fn open_start(&mut self) -> Vec<Effect> {
        if !self.start_open {
            self.start_form.reset();
            // Before the first state the snapshot picks the default project.
            if self.snapshots > 0 {
                self.start_form.refresh(&self.core_state);
            }
        }
        self.start_open = true;
        self.inline = None;
        // Its end input is hidden under the Start view.
        self.running_view.reset();
        self.now = jiff::Timestamp::now();
        let mut effects = self.show(WindowKind::Main);
        if matches!(self.windows.main, WindowState::Open(_)) {
            effects.push(Effect::Focus(ui::start_form::DESCRIPTION_ID));
        }
        effects
    }

    #[allow(clippy::too_many_lines)] // one arm per event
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
                if self.main_shown() {
                    self.send(Command::WindowOpened);
                } else if self.background.is_suspended() {
                    self.send(Command::Suspended);
                }
                if self.month_shown() {
                    self.send(Command::MonthOpened);
                }
                vec![]
            }
            worker::Event::Flushed => vec![Effect::ExtraTime(false)],
            worker::Event::State(state) => {
                // The saved edit was accepted.
                self.saved = None;
                let running = |s: &worker::AppState| s.running.as_ref().map(|e| e.id);
                if running(&state) != running(&self.core_state) {
                    // A half-entered end belonged to the previous entry.
                    self.running_view.reset();
                }
                self.core_state = *state;
                self.local_catalog.catalog_changed(&self.core_state.catalog);
                self.close_unfit_editor();
                self.running_color = self.core_state.running.as_ref().and_then(|e| {
                    tt_core::catalog::entry_color(
                        &self.core_state.catalog,
                        e,
                        self.core_state.current,
                    )
                });
                self.snapshots += 1;
                self.now = jiff::Timestamp::now();
                self.start_form.refresh(&self.core_state);
                let mut effects = self.idle_on_snapshot();
                effects.extend(self.check_overrun());
                self.refresh_tray();
                self.refresh_history();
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
                        effects.extend(self.show(WindowKind::Welcome));
                    }
                }
                effects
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
            worker::Event::Notice(message) => self.on_notice(message),
            worker::Event::EntryCount(count) => {
                self.local_catalog.counted(count);
                vec![]
            }
            worker::Event::EditPreview(preview) => {
                self.now = jiff::Timestamp::now();
                if let Some(edit) = &mut self.inline {
                    let outcome = edit.preview(preview, &self.core_state, self.now);
                    return self.on_inline_outcome(outcome);
                }
                vec![]
            }
            worker::Event::Stopped => {
                self.core = None;
                self.finish_quit()
            }
        }
    }

    /// Closes the editor when its entry is gone (deleted, or no longer
    /// loaded) or was stopped or started: the editor no longer fits it.
    fn close_unfit_editor(&mut self) {
        if let Some(edit) = &self.inline
            && self
                .entry(edit.id)
                .is_none_or(|e| e.end.is_some() != edit.original().end.is_some())
        {
            self.inline = None;
        }
    }

    /// A refused command: shown above the history; a refused in-place save
    /// opens again with the user's value, unless another editor is open.
    fn on_notice(&mut self, message: String) -> Vec<Effect> {
        self.notice = Some(message);
        let Some(mut edit) = self.saved.take() else {
            return vec![];
        };
        if self.inline.is_some() {
            return vec![];
        }
        self.inline_serial += 1;
        edit.refused(self.inline_serial);
        self.show_inline(edit)
    }

    /// Shows `edit` with its input focused; the times ask for a preview.
    fn show_inline(&mut self, mut edit: ui::inline_edit::InlineEdit) -> Vec<Effect> {
        if let Some(command) = edit.ask_preview() {
            self.send(command);
        }
        let focus = edit.focus_id;
        self.inline = Some(edit);
        vec![Effect::Focus(focus)]
    }

    fn create_tray(&mut self) -> Vec<Effect> {
        if self.lifecycle != Lifecycle::Running {
            return vec![];
        }
        let factory = match std::mem::replace(&mut self.tray, TrayState::None) {
            TrayState::Pending(factory) => factory,
            other => {
                self.tray = other;
                return vec![];
            }
        };
        match factory() {
            Ok(tray) => {
                self.tray = TrayState::Present(tray);
                self.refresh_tray();
                vec![]
            }
            Err(e) => {
                tracing::warn!(reason = %e, "running without a tray icon");
                self.tray = TrayState::Absent(e);
                self.show(WindowKind::Main)
            }
        }
    }

    /// Gives the tray the menu and status for the current state.
    fn refresh_tray(&mut self) {
        let breaks = self.break_types();
        let pomodoro = self.pomodoro_view().map(|(phase, _)| phase.is_some());
        let update = self.update.tray_item();
        if let TrayState::Present(tray) = &mut self.tray {
            let menu = tray::menu(
                &self.core_state,
                self.options.time_format,
                &breaks,
                pomodoro,
                update,
            );
            if self.tray_menu.as_ref() != Some(&menu) {
                tray.set_menu(&menu);
                self.tray_menu = Some(menu);
            }
        }
        self.refresh_status();
    }

    /// Rebuilds the history list if what it shows changed.
    fn refresh_history(&mut self) {
        self.history
            .refresh(&self.core_state, self.now, self.options.time_format);
    }

    /// Gives the tray what changed in its status (the menu has no clock).
    fn refresh_status(&mut self) {
        let paused = self.idle_paused();
        let phase = self
            .pomodoro_view()
            .and_then(|(phase, every)| Some((phase?, every)));
        let status = status::derive(
            &self.core_state,
            paused.as_ref(),
            phase,
            self.now,
            &self.settings,
        );
        let TrayState::Present(tray) = &mut self.tray else {
            return;
        };
        let status = status.into_status(self.os);
        let change = StatusChange::between(self.tray_status.as_ref(), &status);
        if !change.is_empty() {
            tray.set_status(&change);
            self.tray_status = Some(status);
        }
    }

    /// The tray draws the status title (macOS; Linux label hosts).
    fn tray_shows_title(&self) -> bool {
        matches!(&self.tray, TrayState::Present(tray) if tray.shows_title())
    }

    /// While an entry runs or a Pomodoro phase counts down: every second
    /// with the main or month window open, else as often as the tray status changes;
    /// `None` without either.
    fn status_tick(&self) -> Option<Duration> {
        self.tick_anchor()?;
        if self.shows_time() {
            Some(status::SECOND)
        } else if matches!(self.tray, TrayState::Present(_)) {
            Some(status::tick_period(&self.settings, self.tray_shows_title()))
        } else {
            None
        }
    }

    /// A window with growing totals is open: main (which also has a phone's
    /// screens) or month.
    fn shows_time(&self) -> bool {
        self.main_shown() || matches!(self.windows.month, WindowState::Open(_))
    }

    /// What the status ticker aligns to: the Pomodoro phase's end while one
    /// counts down, else the running entry's start.
    fn tick_anchor(&self) -> Option<jiff::Timestamp> {
        self.pomodoro
            .due()
            .or_else(|| self.core_state.running.as_ref().map(|e| e.start))
    }

    /// Re-reads what the user may have changed in the system's settings.
    fn on_focused(&mut self) -> Vec<Effect> {
        let mut effects = self.detect_theme();
        if self.os.is_mobile() {
            effects.push(Effect::DetectTimeFormat);
            effects.push(self.check_notifications());
        }
        effects
    }

    fn on_tray(&mut self, event: &TrayEvent) -> Vec<Effect> {
        let action = match event {
            TrayEvent::Activate => Some(MenuAction::OpenWindow),
            TrayEvent::Menu(id) => MenuAction::parse(id),
        };
        let Some(action) = action else {
            tracing::debug!(?event, "tray item without action");
            return vec![];
        };
        match action {
            MenuAction::Stop => {
                self.send(Command::Stop { end: None });
                vec![]
            }
            MenuAction::Pomodoro(msg) => self.on_pomodoro(msg),
            MenuAction::TakeBreak(key) => {
                let types = self.break_types();
                if let Some(t) = types.iter().find(|t| tray::break_key(&t.name) == key) {
                    let break_type = t.name.clone();
                    self.send(Command::TakeBreak {
                        break_type,
                        at: None,
                    });
                }
                vec![]
            }
            MenuAction::EndBreak => {
                self.send(Command::EndBreak { at: None });
                vec![]
            }
            MenuAction::StartRecent(key) => {
                let recent = &self.core_state.recent.combinations;
                if let Some(recent) = recent.iter().find(|r| tray::recent_key(r) == key) {
                    let request = recent.start_request();
                    self.send(Command::Start {
                        request,
                        mode: None,
                    });
                }
                vec![]
            }
            MenuAction::StartForm => self.open_start(),
            MenuAction::Month => self.show(WindowKind::Month),
            MenuAction::About => self.show(WindowKind::About),
            MenuAction::Update => self.show_update(),
            MenuAction::OpenWindow => self.show(WindowKind::Main),
            MenuAction::Settings => self.show(WindowKind::Settings),
            MenuAction::Quit => self.quit_by_user(),
        }
    }

    /// macOS: the Dock icon effect when its wanted state changed.
    fn dock_icon_effects(&mut self) -> Vec<Effect> {
        if self.os != Os::MacOs || self.lifecycle != Lifecycle::Running {
            return vec![];
        }
        let any_window = self.windows.any();
        let visible = tray::dock_icon_visible(self.settings.menu_bar_only, any_window);
        if self.dock_icon == Some(visible) {
            return vec![];
        }
        self.dock_icon = Some(visible);
        vec![Effect::SetDockIcon {
            visible,
            activate: visible && any_window && !self.options.background,
        }]
    }

    /// Opens or focuses a window; on mobile a screen in the only window.
    fn show(&mut self, kind: WindowKind) -> Vec<Effect> {
        if self.lifecycle != Lifecycle::Running {
            return vec![];
        }
        let mut effects = vec![];
        if self.os.is_mobile() {
            if kind != WindowKind::Main {
                self.open_screen(kind);
                if kind == WindowKind::Month {
                    self.on_month_shown();
                }
                return effects;
            }
            effects = self.close_screens();
        }
        match self.windows.get(kind) {
            WindowState::Closed => {
                self.windows.set(kind, WindowState::Opening(None));
                effects.push(Effect::OpenWindow(kind));
            }
            WindowState::Opening(_) => {}
            // A background (dev/test) instance never takes focus.
            WindowState::Open(_) if self.options.background => {}
            WindowState::Open(id) => effects.push(Effect::FocusWindow(id)),
        }
        effects
    }

    /// Closes the window or screen if it is open; never quits.
    fn close_kind(&mut self, kind: WindowKind) -> Vec<Effect> {
        match self.windows.get(kind) {
            WindowState::Open(id) => self.close(id, false),
            _ => self.close_screen(kind),
        }
    }

    fn close_window(&mut self, id: window::Id) -> Vec<Effect> {
        self.close(id, true)
    }

    fn close(&mut self, id: window::Id, quit_without_tray: bool) -> Vec<Effect> {
        let mut effects = vec![Effect::CloseWindow(id)];
        effects.extend(self.forget_window(id, quit_without_tray));
        effects
    }

    /// Without a tray, closing the main window quits (if `quit_without_tray`).
    fn forget_window(&mut self, id: window::Id, quit_without_tray: bool) -> Vec<Effect> {
        let Some(kind) = self.windows.kind_of(id) else {
            return vec![];
        };
        self.windows.set(kind, WindowState::Closed);
        let mut effects = self.leave(kind);
        if kind == WindowKind::Main
            && quit_without_tray
            && matches!(self.tray, TrayState::Absent(_))
        {
            effects.extend(self.quit());
        }
        effects
    }

    /// Clean-up after a window or screen closed.
    fn leave(&mut self, kind: WindowKind) -> Vec<Effect> {
        match kind {
            WindowKind::Main => {
                self.start_open = false;
                self.inline = None;
                self.send(Command::WindowClosed);
            }
            WindowKind::Settings => {
                self.settings_flow = None;
                self.confirm_remove = None;
                self.local_catalog = ui::local_catalog::LocalCatalog::default();
            }
            WindowKind::Welcome => {
                self.welcome_flow = Flow::new();
                // Closing it without choosing counts as a choice.
                if self.lifecycle == Lifecycle::Running {
                    return self.finish_onboarding(false);
                }
            }
            WindowKind::About => {}
            WindowKind::Update => self.update.leave(),
            WindowKind::Month => self.send(Command::MonthClosed),
            // Closing the prompt without an answer leaves the entry ended.
            WindowKind::Idle => {
                if self.idle_prompt.is_some() {
                    return self.answer_idle(tt_core::idle::Answer::StayStopped);
                }
            }
        }
        vec![]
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

    /// Also while the app already quits for an update: then it stays closed.
    fn quit_by_user(&mut self) -> Vec<Effect> {
        self.update.after_quit = None;
        self.quit()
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
        // An exact last tick: a relaunch counts the time Stint was closed.
        if self.core_state.running.is_some()
            && let Some(file) = &self.idle_tick_file
        {
            effects.push(Effect::RecordTick(file.clone(), jiff::Timestamp::now()));
        }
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
        // Removes the icon before the process exits.
        self.tray = TrayState::None;
        let mut effects: Vec<_> = self.update.after_quit().into_iter().collect();
        effects.push(if self.terminate_pending {
            Effect::ReplyTerminate
        } else {
            Effect::Exit
        });
        effects
    }

    /// A window of `kind` is being created with `id`.
    pub(crate) fn window_requested(&mut self, kind: WindowKind, id: window::Id) {
        if self.windows.get(kind) == WindowState::Opening(None) {
            self.windows.set(kind, WindowState::Opening(Some(id)));
        }
    }

    /// Turns effects into iced tasks.
    #[allow(clippy::too_many_lines)] // one arm per effect
    pub fn perform(&mut self, effects: Vec<Effect>) -> Task<Message> {
        Task::batch(effects.into_iter().map(|effect| {
            match effect {
                Effect::OpenWindow(kind) => {
                    let mut settings = window_settings(kind);
                    if kind == WindowKind::Month {
                        settings.size = ui::month::size(self.settings.experimental.this_month_goal);
                    }
                    let (id, open) = window::open(settings);
                    self.origins.shown(id, focus::front_app());
                    self.window_requested(kind, id);
                    open.map(move |id| Message::WindowOpened(kind, id))
                }
                Effect::SetWindowIcon(id) => set_window_icon(id),
                Effect::FocusWindow(id) => {
                    self.origins.shown(id, focus::front_app());
                    window::gain_focus(id)
                }
                Effect::CloseWindow(id) => match self.origins.take(id) {
                    Some(app) if self.windows.any() => Task::future(focus::go_back(app))
                        .discard()
                        .chain(window::close(id)),
                    _ => window::close(id),
                },
                Effect::ResizeWindow(id, size) => window::resize(id, size),
                // iced knows the phone's theme.
                Effect::DetectTheme if self.os.is_mobile() => iced::system::theme()
                    .map(|mode| Message::OsThemeDetected(theme::from_mode(mode))),
                Effect::DetectTheme => Task::perform(
                    async {
                        tokio::task::spawn_blocking(theme::detect)
                            .await
                            .unwrap_or(Theme::Light)
                    },
                    Message::OsThemeDetected,
                ),
                Effect::DetectTimeFormat => {
                    Task::done(Message::TimeFormatDetected(ui::TimeFormat::system()))
                }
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
                Effect::CreateTray => Task::done(Message::CreateTray),
                Effect::Focus(id) => iced::advanced::widget::operate(ui::focus_at_end(id)),
                Effect::Reveal(id) => iced::advanced::widget::operate(ui::reveal(id)),
                Effect::OpenIdleSource(threshold) => {
                    Task::perform(idle::open_source(threshold), Message::IdleSource)
                }
                Effect::RecordTick(file, at) => Task::future(idle::record_tick(file, at)).discard(),
                Effect::Notify { title, body } => Task::future(idle::notify(title, body)).discard(),
                Effect::ScheduleNotices(notices) => {
                    // At once, so that a later list cannot be overtaken.
                    tt_platform::notify::schedule(&background::later(
                        notices,
                        jiff::Timestamp::now(),
                    ));
                    Task::none()
                }
                Effect::CheckNotifications { asked } => Task::perform(
                    background::permission(move || notify::permission(asked)),
                    Message::Notifications,
                ),
                Effect::AskNotifications => Task::perform(
                    background::permission(|| {
                        notify::request();
                        notify::permission(true)
                    }),
                    Message::Notifications,
                ),
                Effect::SavePhoneState => {
                    // At once: the system may end the app any time.
                    self.background.save();
                    Task::none()
                }
                Effect::ExtraTime(on) => {
                    self.background.extra_time = on.then(ExtraTime::begin);
                    Task::none()
                }
                Effect::SetDockIcon { visible, activate } => {
                    #[cfg(target_os = "macos")]
                    tt_platform::macos::set_dock_icon(visible, activate);
                    #[cfg(not(target_os = "macos"))]
                    let _ = (visible, activate);
                    Task::none()
                }
                Effect::CheckForUpdates => self.update.check_task(),
                Effect::DownloadUpdate(update) => self.update.download_task(update),
                Effect::InstallUpdate(kind, file) => self.update.install_task(kind, file),
                Effect::StartAfterQuit(after_quit) => {
                    if let Err(e) = after_quit.spawn() {
                        tracing::error!(error = %e, "starting the new version failed");
                        let notice = ui::update::not_started();
                        tt_platform::notify::show(ui::APP_NAME, &notice.title, &notice.body);
                    }
                    Task::none()
                }
                Effect::OpenUrl(url) => {
                    if let Err(e) = tt_platform::links::open(&url) {
                        tracing::warn!(%url, error = %e, "opening link failed");
                    }
                    Task::none()
                }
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
            window::events().filter_map(|(id, event)| match event {
                window::Event::Focused => Some(Message::WindowFocused(id)),
                window::Event::Unfocused if cfg!(target_os = "macos") => {
                    Some(Message::WindowUnfocused(id))
                }
                window::Event::Suspended => Some(Message::Suspended),
                window::Event::Resumed => Some(Message::Resumed),
                window::Event::Rescaled(_) if cfg!(windows) => Some(Message::WindowRescaled(id)),
                _ => None,
            }),
        ];
        // On macOS Cmd+Q belongs to the app menu and arrives as `TerminateRequested`.
        // Mobile apps have no Quit.
        #[cfg(not(target_os = "macos"))]
        let keys =
            (!self.os.is_mobile()).then(|| iced::keyboard::listen().filter_map(quit_shortcut));
        #[cfg(target_os = "macos")]
        let keys = None;
        let phone_theme = self.os.is_mobile().then(|| {
            iced::system::theme_changes()
                .map(|mode| Message::OsThemeDetected(theme::from_mode(mode)))
        });
        // One aligned status ticker while an entry runs or a phase counts
        // down; the main and month windows also tick every minute for "now",
        // the day labels and the month while no entry runs.
        let status_tick = self
            .status_tick()
            .zip(self.tick_anchor())
            .map(|(period, anchor)| {
                Subscription::run_with((anchor, period, self.snapshots), |&(start, period, _)| {
                    status::ticks(Arc::new(SystemClock), start, period)
                })
                .map(Message::StatusTick)
            });
        let idle_poll = self
            .idle_poll_interval()
            .zip(self.idle_source.as_ref().and_then(|s| s.as_ref().ok()))
            .map(|(every, source)| {
                Subscription::run_with((source.clone(), every), |(source, every)| {
                    idle::polls(source.clone(), *every)
                })
            });
        let break_due = self
            .break_notice()
            .filter(|_| self.may_act())
            .map(|(due, _)| wake_at(due).map(|()| Message::BreakDue));
        let pomodoro_due = self
            .pomodoro
            .due()
            .filter(|_| self.may_act())
            .map(|due| wake_at(due).map(|()| Message::PomodoroDue));
        // While nothing runs (the status ticker covers a running entry);
        // each second while the Start view shows an elapsed time.
        let tick = (self.shows_time() && self.core_state.running.is_none()).then(|| {
            let every = if self.start_open {
                status::SECOND
            } else {
                status::MINUTE
            };
            iced::time::every(every).map(|_| Message::Tick)
        });
        let updates = self
            .checks_for_updates()
            .then(|| Subscription::run(update::ticks));
        Subscription::batch(
            [core]
                .into_iter()
                .chain(windows)
                .chain(keys)
                .chain(phone_theme)
                .chain(status_tick)
                .chain(idle_poll)
                .chain(break_due)
                .chain(pomodoro_due)
                .chain(tick)
                .chain(updates),
        )
    }

    pub fn view(&self, window: window::Id) -> Element<'_, Message> {
        match self.windows.kind_of(window) {
            Some(WindowKind::Main) if self.os.is_mobile() => self.view_screens(),
            Some(kind) => self.view_kind(kind),
            // A window being closed.
            None => iced::widget::space().boxed(),
        }
    }

    fn view_kind(&self, kind: WindowKind) -> Element<'_, Message> {
        let mobile = self.os.is_mobile();
        match kind {
            WindowKind::Settings => ui::settings::window(&ui::settings::SettingsView {
                settings: &self.settings,
                os: self.os,
                status_settings: self.tray_shows_title(),
                idle_unavailable: self.idle_unavailable(),
                notifications_off: self.background.notifications == Permission::Denied,
                breaks_supported: self.core_state.capabilities.breaks,
                tray_hint: match &self.tray {
                    TrayState::Absent(reason) => Some(tray::no_tray_hint(reason)),
                    _ => None,
                },
                updates: self.update.is_offered(),
                start_at_login_error: self.start_at_login_error.as_deref(),
                save_error: self.save_error.as_deref(),
                core: &self.core_state,
                flow: self.settings_flow.as_ref(),
                confirm_remove: self.confirm_remove,
                local_catalog: &self.local_catalog,
                notice: self.notice.as_deref(),
            }),
            WindowKind::Welcome => {
                ui::welcome::window(&self.welcome_flow, self.welcome_adding, &self.core_state)
            }
            WindowKind::Idle => match &self.idle_prompt {
                Some(prompt) => {
                    ui::idle_prompt::window(prompt, &self.core_state, self.options.time_format)
                }
                None => iced::widget::space().boxed(),
            },
            WindowKind::About => ui::about::window(!mobile),
            WindowKind::Month => ui::month::window(
                &self.core_state,
                self.settings.experimental.goal(),
                self.now,
            ),
            WindowKind::Update => {
                let pomodoro = self
                    .pomodoro_view()
                    .is_some_and(|(phase, _)| phase.is_some());
                let running = self.core_state.running.is_some();
                ui::update::window(&self.update.phase, running, pomodoro)
            }
            WindowKind::Main => ui::main_window(ui::MainView {
                core: &self.core_state,
                app_commands: match self.tray {
                    _ if mobile => ui::AppCommands::WithoutQuit,
                    TrayState::Absent(_) => ui::AppCommands::WithQuit,
                    _ => ui::AppCommands::InTray,
                },
                covered: self.main_covered(),
                catch_up_details: self.catch_up_details,
                include_unmatched: self.include_unmatched,
                notice: self.notice.as_deref(),
                start_form: self.start_open.then_some(&self.start_form),
                running_view: &self.running_view,
                break_types: self.break_types(),
                history: &self.history,
                inline: self.inline.as_ref(),
                running_color: self.running_color,
                confirm_delete: self.confirm_delete.as_ref(),
                now: self.now,
                time: self.options.time_format,
                pomodoro: self.pomodoro_view(),
            }),
        }
    }

    pub fn title(&self, window: window::Id) -> String {
        match self.windows.kind_of(window) {
            Some(WindowKind::About) => ui::about::TITLE.to_owned(),
            None | Some(WindowKind::Main) => ui::APP_NAME.to_owned(),
            Some(kind) => format!("{} — {}", kind.name(), ui::APP_NAME),
        }
    }
}

/// The break type the app records breaks with: the first available one,
/// only with "Use breaks" on.
fn break_type_in_use<'a>(core: &'a AppState, settings: &Settings) -> Option<&'a str> {
    settings
        .use_breaks
        .then(|| tt_core::breaks::first_available(&core.capabilities, &core.catalog))
        .flatten()
}

/// Fires once at `due` (at once when it passed).
fn wake_at(due: jiff::Timestamp) -> Subscription<()> {
    Subscription::run_with(due, |&due| {
        let wait = due.duration_since(jiff::Timestamp::now());
        futures::stream::once(tokio::time::sleep(
            wait.max(jiff::SignedDuration::ZERO).unsigned_abs(),
        ))
    })
}

fn window_settings(kind: WindowKind) -> window::Settings {
    // Size, and the minimum size of a resizable window.
    let (size, min) = match kind {
        WindowKind::Main => (Size::new(520.0, 560.0), Some(Size::new(400.0, 420.0))),
        WindowKind::Settings => (
            Size::new(ui::settings::width(), 600.0),
            Some(Size::new(ui::settings::min_width(), 360.0)),
        ),
        WindowKind::Welcome => (Size::new(520.0, 480.0), Some(Size::new(400.0, 320.0))),
        // Sized to their content.
        WindowKind::Idle => (ui::idle_prompt::size(false), None),
        WindowKind::About => (ui::about::size(), None),
        WindowKind::Month => (ui::month::size(false), None),
        WindowKind::Update => (ui::update::size(), None),
    };
    window::Settings {
        size,
        min_size: min,
        resizable: min.is_some(),
        exit_on_close_request: false,
        // Wayland app_id / X11 WM_CLASS: links the window to `<APP_ID>.desktop`
        // (icon and name in the dock and window switcher).
        #[cfg(target_os = "linux")]
        platform_specific: window::settings::PlatformSpecific {
            application_id: tt_core::dirs::APP_ID.to_owned(),
            ..Default::default()
        },
        // Windows: the small icon from creation on; `set_window_icon` adds the big one
        // once the window is open.
        #[cfg(windows)]
        icon: creation_icon(),
        ..window::Settings::default()
    }
}

/// The app icon for window creation: the window shows before
/// [`Effect::SetWindowIcon`] runs.
#[cfg(windows)]
fn creation_icon() -> Option<window::Icon> {
    let asset = tt_platform::tray::icons::Asset {
        png: include_bytes!("../../../packaging/icons/hicolor/32x32/apps/io.soylent.stint.png"),
        template: false,
    };
    asset
        .decode()
        .and_then(|rgba| {
            window::icon::from_rgba(rgba.pixels, rgba.width, rgba.height).map_err(|e| e.to_string())
        })
        .inspect_err(|e| tracing::warn!("window icon: {e}"))
        .ok()
}

/// Gives window `id` the exe's embedded icon on Windows (see
/// [`tt_platform::windows::set_window_icon`]).
#[cfg(windows)]
fn set_window_icon(id: window::Id) -> Task<Message> {
    use window::raw_window_handle::RawWindowHandle;
    window::run(id, |w| {
        if let Ok(RawWindowHandle::Win32(h)) = w.window_handle().map(|h| h.as_raw()) {
            if let Err(e) = tt_platform::windows::set_window_icon(h.hwnd.get()) {
                tracing::warn!("window icon: {e}");
            }
        } else {
            tracing::warn!("window icon: no Win32 window handle");
        }
    })
    .discard()
}

#[cfg(not(windows))]
fn set_window_icon(_: window::Id) -> Task<Message> {
    Task::none()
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

mod background;
mod focus;
mod idle;
mod pomodoro;
mod screens;
#[cfg(test)]
mod tests;
mod update;

pub use update::{Checked, Update, Updates};
