//! Application state and lifecycle (`iced::daemon`).
//!
//! `update` returns [`Effect`]s instead of iced tasks so lifecycle decisions are
//! unit-testable; [`App::perform`] turns them into tasks.

use std::time::Duration;

use iced::{Element, Size, Subscription, Task, Theme, window};
use tokio::sync::mpsc::UnboundedSender;
use tt_core::settings::{Settings, SettingsStore, ThemePreference};
use tt_core::worker::{self, AppState, Command};
use tt_platform::single_instance::InstanceHandle;

use crate::{theme, ui};

/// How long Quit waits for the core worker before exiting anyway.
pub const QUIT_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone)]
pub enum Message {
    Core(worker::Event),
    /// A second instance was launched.
    Activate,
    /// macOS: the Dock icon was clicked.
    Reopen,
    /// macOS: Quit from the app menu, Dock or logout; needs a terminate reply.
    TerminateRequested,
    WindowOpened(window::Id),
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
    StartAtLoginToggled(bool),
    StartAtLoginApplied(Result<(), String>),
}

/// Side effects requested by [`App::update`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    OpenWindow,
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainWindow {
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

/// Launch-time behavior switches.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    /// Register/unregister the OS login item (off for isolated profiles).
    pub manage_login_items: bool,
    /// Open windows without taking focus.
    pub background: bool,
}

/// Everything [`App::new`] needs from the outside world.
pub struct Deps {
    pub store: SettingsStore,
    pub settings: Settings,
    pub options: Options,
    /// Released on Quit so a relaunch during shutdown starts a fresh instance.
    pub instance: Option<InstanceHandle>,
}

impl Deps {
    /// Default settings and options.
    pub fn new(store: SettingsStore) -> Self {
        Self {
            store,
            settings: Settings::default(),
            options: Options::default(),
            instance: None,
        }
    }
}

pub struct App {
    window: MainWindow,
    lifecycle: Lifecycle,
    /// macOS asked to terminate and waits for our reply.
    terminate_pending: bool,
    core: Option<UnboundedSender<Command>>,
    core_state: AppState,
    store: SettingsStore,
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
}

impl App {
    pub fn new(deps: Deps) -> Self {
        Self {
            window: MainWindow::Closed,
            lifecycle: Lifecycle::Running,
            terminate_pending: false,
            core: None,
            core_state: AppState::default(),
            store: deps.store,
            settings: deps.settings,
            unsaved: false,
            start_at_login_error: None,
            save_error: None,
            show_about: false,
            os_theme: None,
            options: deps.options,
            instance: deps.instance,
        }
    }

    /// Initial state plus the effects of launching: open the main window and
    /// reconcile the login item with the settings.
    pub fn boot(deps: Deps) -> (Self, Vec<Effect>) {
        let mut app = Self::new(deps);
        let mut effects = app.show_window();
        if app.options.manage_login_items {
            effects.push(Effect::ApplyStartAtLogin(app.settings.start_at_login));
        }
        (app, effects)
    }

    pub fn window(&self) -> MainWindow {
        self.window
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

    pub fn update(&mut self, message: Message) -> Vec<Effect> {
        tracing::debug!(?message, "update");
        match message {
            Message::Core(event) => self.on_core_event(event),
            Message::Activate | Message::Reopen => self.show_window(),
            Message::TerminateRequested => {
                self.terminate_pending = true;
                if self.lifecycle == Lifecycle::Done {
                    vec![Effect::ReplyTerminate]
                } else {
                    self.quit()
                }
            }
            Message::WindowOpened(id) if self.lifecycle != Lifecycle::Running => {
                vec![Effect::CloseWindow(id)]
            }
            Message::WindowOpened(id) => {
                self.window = MainWindow::Open(id);
                let mut effects = self.detect_theme();
                if self.options.background {
                    effects.push(Effect::ReturnFocus);
                }
                effects
            }
            Message::CloseRequested(id) => self.close_window(id),
            Message::CloseMainWindow => match self.window {
                MainWindow::Open(id) => self.close_window(id),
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
        }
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
                vec![]
            }
            worker::Event::State(state) => {
                self.core_state = state;
                vec![]
            }
            worker::Event::SaveFailed(error) => {
                self.save_error = Some(error);
                vec![]
            }
            worker::Event::Stopped => {
                self.core = None;
                self.finish_quit()
            }
        }
    }

    fn show_window(&mut self) -> Vec<Effect> {
        match self.window {
            _ if self.lifecycle != Lifecycle::Running => vec![],
            MainWindow::Closed => {
                self.window = MainWindow::Opening;
                vec![Effect::OpenWindow]
            }
            MainWindow::Opening => vec![],
            // A background (dev/test) instance never takes focus.
            MainWindow::Open(_) if self.options.background => vec![],
            MainWindow::Open(id) => vec![Effect::FocusWindow(id)],
        }
    }

    fn close_window(&mut self, id: window::Id) -> Vec<Effect> {
        self.forget_window(id);
        vec![Effect::CloseWindow(id)]
    }

    fn forget_window(&mut self, id: window::Id) {
        if self.window == MainWindow::Open(id) {
            self.window = MainWindow::Closed;
            self.show_about = false;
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
        if let MainWindow::Open(id) = self.window {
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
            Effect::OpenWindow => {
                let (_, open) = window::open(main_window_settings());
                open.map(Message::WindowOpened)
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
        }))
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let core = Subscription::run_with(self.store.clone(), |store| worker::run(store.clone()))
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
        Subscription::batch([core].into_iter().chain(windows).chain(keys))
    }

    pub fn view(&self, _window: window::Id) -> Element<'_, Message> {
        ui::main_window(&ui::MainView {
            settings: &self.settings,
            start_at_login_error: self.start_at_login_error.as_deref(),
            save_error: self.save_error.as_deref(),
            show_about: self.show_about,
        })
    }
}

fn main_window_settings() -> window::Settings {
    window::Settings {
        size: Size::new(480.0, 360.0),
        min_size: Some(Size::new(360.0, 280.0)),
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
        iced::keyboard::Event::KeyPressed { key, modifiers, .. }
            if is_quit_shortcut(&key, modifiers) =>
        {
            Some(Message::Quit)
        }
        _ => None,
    }
}

/// Ctrl+Q (Windows, Linux).
pub fn is_quit_shortcut(key: &iced::keyboard::Key, modifiers: iced::keyboard::Modifiers) -> bool {
    use iced::keyboard::{Key, Modifiers};
    modifiers == Modifiers::CTRL
        && matches!(key.as_ref(), Key::Character(c) if c.eq_ignore_ascii_case("q"))
}

#[cfg(test)]
mod tests {
    use futures::StreamExt;
    use iced::keyboard::key::Named;
    use iced::keyboard::{Key, Modifiers};

    use super::*;

    fn deps(dir: &tempfile::TempDir) -> Deps {
        Deps::new(SettingsStore::new(dir.path().join("settings.toml")))
    }

    fn app() -> (App, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        (App::new(deps(&dir)), dir)
    }

    /// Opens the main window and returns its id.
    fn open(app: &mut App) -> window::Id {
        assert_eq!(app.update(Message::Activate), [Effect::OpenWindow]);
        let id = window::Id::unique();
        assert_eq!(app.update(Message::WindowOpened(id)), [Effect::DetectTheme]);
        id
    }

    fn with_core(app: &mut App) -> tokio::sync::mpsc::UnboundedReceiver<Command> {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        assert_eq!(app.update(Message::Core(worker::Event::Ready(tx))), []);
        rx
    }

    #[test]
    fn boot_opens_window_and_reconciles_login_item() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(App::boot(deps(&dir)).1, [Effect::OpenWindow]);

        let mut managed = deps(&dir);
        managed.options.manage_login_items = true;
        managed.settings.start_at_login = true;
        assert_eq!(
            App::boot(managed).1,
            [Effect::OpenWindow, Effect::ApplyStartAtLogin(true)]
        );
    }

    #[test]
    fn opening_window_is_not_duplicated() {
        let (mut app, _dir) = app();
        assert_eq!(app.update(Message::Activate), [Effect::OpenWindow]);
        assert_eq!(app.window(), MainWindow::Opening);
        assert_eq!(app.update(Message::Reopen), []);
    }

    #[test]
    fn activate_and_reopen_open_or_focus_window() {
        for message in [Message::Activate, Message::Reopen] {
            let (mut app, _dir) = app();
            assert_eq!(app.update(message.clone()), [Effect::OpenWindow]);
            let id = window::Id::unique();
            app.update(Message::WindowOpened(id));
            assert_eq!(app.update(message), [Effect::FocusWindow(id)]);
        }
    }

    #[test]
    fn background_launch_never_takes_focus() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new(Deps {
            options: Options {
                background: true,
                ..Options::default()
            },
            ..deps(&dir)
        });
        app.update(Message::Activate);
        assert_eq!(
            app.update(Message::WindowOpened(window::Id::unique())),
            [Effect::DetectTheme, Effect::ReturnFocus]
        );
        assert_eq!(app.update(Message::Activate), []);
    }

    #[test]
    fn close_request_closes_window_and_keeps_running() {
        let (mut app, _dir) = app();
        let id = open(&mut app);
        assert_eq!(
            app.update(Message::CloseRequested(id)),
            [Effect::CloseWindow(id)]
        );
        assert_eq!(app.window(), MainWindow::Closed);
        // Still running: a relaunch creates a new window.
        assert_eq!(app.update(Message::Activate), [Effect::OpenWindow]);
    }

    #[test]
    fn close_main_window_closes_only_when_open() {
        let (mut app, _dir) = app();
        assert_eq!(app.update(Message::CloseMainWindow), []);
        let id = open(&mut app);
        assert_eq!(
            app.update(Message::CloseMainWindow),
            [Effect::CloseWindow(id)]
        );
    }

    #[test]
    fn window_closed_elsewhere_is_tracked() {
        let (mut app, _dir) = app();
        let id = open(&mut app);
        app.update(Message::WindowClosed(id));
        assert_eq!(app.window(), MainWindow::Closed);
    }

    #[test]
    fn theme_follows_detection() {
        let (mut app, _dir) = app();
        assert_eq!(app.theme(), None);
        app.update(Message::OsThemeDetected(Theme::Dark));
        assert_eq!(app.theme(), Some(Theme::Dark));
    }

    #[test]
    fn focus_rereads_os_theme_only_for_system_setting() {
        let (mut app, _dir) = app();
        assert_eq!(app.update(Message::WindowFocused), [Effect::DetectTheme]);
        let _rx = with_core(&mut app);
        app.update(Message::ThemeChanged(ThemePreference::Light));
        assert_eq!(app.update(Message::WindowFocused), []);
        let id = window::Id::unique();
        assert_eq!(app.update(Message::WindowOpened(id)), []);
    }

    #[test]
    fn theme_change_applies_and_saves() {
        let (mut app, _dir) = app();
        let mut rx = with_core(&mut app);
        app.update(Message::OsThemeDetected(Theme::Light));
        assert_eq!(app.update(Message::ThemeChanged(ThemePreference::Dark)), []);
        assert_eq!(app.theme(), Some(Theme::Dark));
        assert_eq!(
            rx.try_recv().unwrap(),
            Command::SaveSettings(Settings {
                theme: ThemePreference::Dark,
                ..Settings::default()
            })
        );
        assert_eq!(
            app.update(Message::ThemeChanged(ThemePreference::System)),
            [Effect::DetectTheme]
        );
        assert_eq!(app.theme(), Some(Theme::Light));
    }

    #[test]
    fn quit_waits_for_core_then_exits() {
        let (mut app, _dir) = app();
        let mut rx = with_core(&mut app);
        let id = open(&mut app);
        assert_eq!(
            app.update(Message::Quit),
            [Effect::CloseWindow(id), Effect::StartQuitTimer]
        );
        assert_eq!(rx.try_recv().unwrap(), Command::Quit);
        assert_eq!(
            app.update(Message::Core(worker::Event::Stopped)),
            [Effect::Exit]
        );
        assert_eq!(app.update(Message::QuitTimedOut), []);
        assert_eq!(app.update(Message::Quit), []);
        assert_eq!(app.update(Message::Activate), []);
    }

    #[test]
    fn quit_releases_single_instance() {
        let dir = tempfile::tempdir().unwrap();
        let instance = InstanceHandle::default();
        let mut app = App::new(Deps {
            instance: Some(instance.clone()),
            ..deps(&dir)
        });
        assert!(!instance.is_released());
        app.update(Message::Quit);
        assert!(instance.is_released());
    }

    #[test]
    fn quit_before_core_ready_stops_core_once_ready() {
        let (mut app, _dir) = app();
        app.update(Message::StartAtLoginToggled(true));
        assert_eq!(app.update(Message::Quit), [Effect::StartQuitTimer]);
        let mut rx = with_core(&mut app);
        assert_eq!(
            rx.try_recv().unwrap(),
            Command::SaveSettings(Settings {
                start_at_login: true,
                ..Settings::default()
            })
        );
        assert_eq!(rx.try_recv().unwrap(), Command::Quit);
    }

    #[test]
    fn window_opening_during_quit_is_closed() {
        let (mut app, _dir) = app();
        let _rx = with_core(&mut app);
        app.update(Message::Activate);
        app.update(Message::Quit);
        let id = window::Id::unique();
        assert_eq!(
            app.update(Message::WindowOpened(id)),
            [Effect::CloseWindow(id)]
        );
    }

    #[test]
    fn save_failure_is_shown_until_next_save() {
        let (mut app, _dir) = app();
        let _rx = with_core(&mut app);
        app.update(Message::Core(worker::Event::SaveFailed("disk full".into())));
        assert_eq!(app.save_error.as_deref(), Some("disk full"));
        app.update(Message::ThemeChanged(ThemePreference::Dark));
        assert_eq!(app.save_error, None);
    }

    #[test]
    fn quit_with_dead_core_exits() {
        let (mut app, _dir) = app();
        drop(with_core(&mut app));
        assert_eq!(
            app.update(Message::Quit),
            [Effect::StartQuitTimer, Effect::Exit]
        );
    }

    #[test]
    fn quit_timeout_exits() {
        let (mut app, _dir) = app();
        let _rx = with_core(&mut app);
        app.update(Message::Quit);
        assert_eq!(app.update(Message::QuitTimedOut), [Effect::Exit]);
    }

    #[test]
    fn macos_terminate_replies_instead_of_exit() {
        let (mut app, _dir) = app();
        let _rx = with_core(&mut app);
        assert_eq!(
            app.update(Message::TerminateRequested),
            [Effect::StartQuitTimer]
        );
        assert_eq!(
            app.update(Message::Core(worker::Event::Stopped)),
            [Effect::ReplyTerminate]
        );
    }

    #[test]
    fn terminate_after_quit_finished_is_answered() {
        let (mut app, _dir) = app();
        app.update(Message::Quit);
        app.update(Message::QuitTimedOut);
        assert_eq!(
            app.update(Message::TerminateRequested),
            [Effect::ReplyTerminate]
        );
    }

    #[test]
    fn toggle_start_at_login_saves_via_core_and_applies() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new(Deps {
            options: Options {
                manage_login_items: true,
                ..Options::default()
            },
            ..deps(&dir)
        });
        let mut rx = with_core(&mut app);
        assert_eq!(
            app.update(Message::StartAtLoginToggled(true)),
            [Effect::ApplyStartAtLogin(true)]
        );
        assert!(app.settings().start_at_login);
        assert_eq!(
            rx.try_recv().unwrap(),
            Command::SaveSettings(Settings {
                start_at_login: true,
                ..Settings::default()
            })
        );
    }

    #[test]
    fn toggle_in_isolated_profile_leaves_login_items_alone() {
        let (mut app, _dir) = app();
        let _rx = with_core(&mut app);
        assert_eq!(app.update(Message::StartAtLoginToggled(true)), []);
    }

    #[test]
    fn quit_shortcut_is_ctrl_q() {
        let q = Key::Character("q".into());
        assert!(is_quit_shortcut(&q, Modifiers::CTRL));
        assert!(is_quit_shortcut(
            &Key::Character("Q".into()),
            Modifiers::CTRL
        ));
        assert!(!is_quit_shortcut(&q, Modifiers::CTRL | Modifiers::SHIFT));
        assert!(!is_quit_shortcut(&q, Modifiers::empty()));
        assert!(!is_quit_shortcut(
            &Key::Named(Named::Escape),
            Modifiers::CTRL
        ));
    }

    #[tokio::test]
    async fn ping_round_trips_through_core() {
        let (mut app, _dir) = app();
        let mut events = Box::pin(worker::run(app.store.clone()));
        let ready = events.next().await.unwrap();
        let worker::Event::Ready(tx) = &ready else {
            panic!("first event must be Ready");
        };
        tx.send(Command::Ping).unwrap();
        app.update(Message::Core(ready));
        app.update(Message::Core(events.next().await.unwrap()));
        assert_eq!(app.core_state().pings, 1);
    }

    #[test]
    fn about_dialog_shows_version() {
        let version = format!("Version {}", env!("CARGO_PKG_VERSION"));
        let (mut app, _dir) = app();
        let id = open(&mut app);

        let mut ui = iced_test::simulator(app.view(id));
        assert!(ui.find(version.as_str()).is_err());
        ui.click("About").unwrap();
        for message in ui.into_messages() {
            app.update(message);
        }

        let mut ui = iced_test::simulator(app.view(id));
        assert!(ui.find(version.as_str()).is_ok(), "About shows {version}");
    }
}
