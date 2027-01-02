use futures::StreamExt;
use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};

use super::*;

mod update;

/// Boot checks whether idle time can be read (default 5-minute threshold).
const PROBE: Effect = Effect::OpenIdleSource(std::time::Duration::from_mins(5));

/// Linux rules (no Dock icon), so results are the same on every OS.
fn deps(dir: &tempfile::TempDir) -> Deps {
    Deps {
        os: Os::Linux,
        ..Deps::new(SettingsStore::new(dir.path().join("settings.toml")))
    }
}

#[cfg(target_os = "linux")]
#[test]
fn every_window_uses_the_desktop_entry_id() {
    for kind in [
        WindowKind::Main,
        WindowKind::Settings,
        WindowKind::Welcome,
        WindowKind::Idle,
        WindowKind::Month,
        WindowKind::Update,
    ] {
        assert_eq!(
            window_settings(kind).platform_specific.application_id,
            tt_core::dirs::APP_ID
        );
    }
}

fn app() -> (App, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    (App::new(deps(&dir)), dir)
}

/// Opens the main window and returns its id.
fn open(app: &mut App) -> window::Id {
    assert_eq!(
        app.update(Message::Activate),
        [Effect::OpenWindow(WindowKind::Main)]
    );
    let id = window::Id::unique();
    assert_eq!(
        app.update(Message::WindowOpened(WindowKind::Main, id)),
        [Effect::SetWindowIcon(id), Effect::DetectTheme]
    );
    id
}

/// Next command that is not a window notification.
fn next_command(rx: &mut tokio::sync::mpsc::UnboundedReceiver<Command>) -> Command {
    loop {
        match rx.try_recv().unwrap() {
            Command::WindowOpened | Command::WindowClosed => {}
            command => return command,
        }
    }
}

fn with_core(app: &mut App) -> tokio::sync::mpsc::UnboundedReceiver<Command> {
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    assert_eq!(app.update(Message::Core(worker::Event::Ready(tx))), []);
    rx
}

#[test]
fn boot_opens_window_and_reconciles_login_item() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        App::boot(deps(&dir)).1,
        [
            Effect::CreateTray,
            PROBE,
            Effect::OpenWindow(WindowKind::Main)
        ]
    );

    let mut managed = deps(&dir);
    managed.options.manage_login_items = true;
    managed.settings.start_at_login = true;
    assert_eq!(
        App::boot(managed).1,
        [
            Effect::CreateTray,
            PROBE,
            Effect::OpenWindow(WindowKind::Main),
            Effect::ApplyStartAtLogin(true)
        ]
    );
}

#[test]
fn mobile_boot_only_opens_the_window() {
    for os in [Os::Ios, Os::Android] {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, effects) = App::boot(Deps {
            os,
            tray: None,
            ..deps(&dir)
        });
        let expected = [
            Effect::ScheduleNotices(vec![]),
            Effect::CheckNotifications { asked: false },
            Effect::OpenWindow(WindowKind::Main),
        ];
        assert_eq!(effects, expected, "{os:?}");
        assert_eq!(app.update(Message::IdleThreshold(10)), [], "{os:?}");
    }
}

#[test]
fn opening_window_is_not_duplicated() {
    let (mut app, _dir) = app();
    assert_eq!(
        app.update(Message::Activate),
        [Effect::OpenWindow(WindowKind::Main)]
    );
    assert_eq!(app.window(), WindowState::Opening(None));
    assert_eq!(app.update(Message::Reopen), []);
}

#[test]
fn activate_and_reopen_open_or_focus_window() {
    for message in [Message::Activate, Message::Reopen] {
        let (mut app, _dir) = app();
        assert_eq!(
            app.update(message.clone()),
            [Effect::OpenWindow(WindowKind::Main)]
        );
        let id = window::Id::unique();
        app.update(Message::WindowOpened(WindowKind::Main, id));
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
    let id = window::Id::unique();
    assert_eq!(
        app.update(Message::WindowOpened(WindowKind::Main, id)),
        [
            Effect::SetWindowIcon(id),
            Effect::DetectTheme,
            Effect::ReturnFocus
        ]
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
    assert_eq!(app.window(), WindowState::Closed);
    // Still running: a relaunch creates a new window.
    assert_eq!(
        app.update(Message::Activate),
        [Effect::OpenWindow(WindowKind::Main)]
    );
}

#[test]
fn close_main_window_closes_only_when_open() {
    let (mut app, _dir) = app();
    assert_eq!(app.update(Message::CloseKind(WindowKind::Main)), []);
    let id = open(&mut app);
    assert_eq!(
        app.update(Message::CloseKind(WindowKind::Main)),
        [Effect::CloseWindow(id)]
    );
}

#[test]
fn window_closed_elsewhere_is_tracked() {
    let (mut app, _dir) = app();
    let id = open(&mut app);
    app.update(Message::WindowClosed(id));
    assert_eq!(app.window(), WindowState::Closed);
}

#[test]
fn theme_follows_detection() {
    let (mut app, _dir) = app();
    assert_eq!(app.theme(), None);
    app.update(Message::OsThemeDetected(Theme::Dark));
    assert_eq!(app.theme(), Some(Theme::Dark));
}

#[test]
fn rescaled_window_gets_its_icon_again() {
    let (mut app, _dir) = app();
    let id = window::Id::unique();
    assert_eq!(
        app.update(Message::WindowRescaled(id)),
        [Effect::SetWindowIcon(id)]
    );
}

#[test]
fn focus_rereads_os_theme_only_for_system_setting() {
    let (mut app, _dir) = app();
    assert_eq!(
        app.update(Message::WindowFocused(window::Id::unique())),
        [Effect::DetectTheme]
    );
    let _rx = with_core(&mut app);
    app.update(Message::ThemeChanged(ThemePreference::Light));
    assert_eq!(app.update(Message::WindowFocused(window::Id::unique())), []);
    let id = window::Id::unique();
    assert_eq!(
        app.update(Message::WindowOpened(WindowKind::Main, id)),
        [Effect::SetWindowIcon(id)]
    );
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
    assert_eq!(next_command(&mut rx), Command::Quit);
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
        app.update(Message::WindowOpened(WindowKind::Main, id)),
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
    use iced::keyboard::key::{Code, Physical};
    let at_q = Physical::Code(Code::KeyQ);
    let elsewhere = Physical::Code(Code::KeyW);
    let q = Key::Character("q".into());
    assert!(is_quit_shortcut(&q, at_q, Modifiers::CTRL));
    assert!(is_quit_shortcut(
        &Key::Character("Q".into()),
        at_q,
        Modifiers::CTRL
    ));
    // Layout-independent position (Russian layout), layout letter otherwise (AZERTY).
    assert!(is_quit_shortcut(
        &Key::Character("й".into()),
        at_q,
        Modifiers::CTRL
    ));
    assert!(is_quit_shortcut(
        &q,
        Physical::Code(Code::KeyA),
        Modifiers::CTRL
    ));
    assert!(!is_quit_shortcut(
        &Key::Character("a".into()),
        at_q,
        Modifiers::CTRL
    ));
    assert!(!is_quit_shortcut(
        &Key::Character("ц".into()),
        elsewhere,
        Modifiers::CTRL
    ));
    assert!(!is_quit_shortcut(
        &q,
        at_q,
        Modifiers::CTRL | Modifiers::SHIFT
    ));
    assert!(!is_quit_shortcut(&q, at_q, Modifiers::empty()));
    assert!(!is_quit_shortcut(
        &Key::Named(Named::Escape),
        at_q,
        Modifiers::CTRL
    ));
}

#[tokio::test]
async fn ping_round_trips_through_core() {
    let (mut app, _dir) = app();
    let mut events = Box::pin(worker::run(app.core_config.clone()));
    let ready = events.next().await.unwrap();
    let worker::Event::Ready(tx) = &ready else {
        panic!("first event must be Ready");
    };
    tx.send(Command::Ping).unwrap();
    app.update(Message::Core(ready));
    while app.core_state().pings == 0 {
        app.update(Message::Core(events.next().await.unwrap()));
    }
    assert_eq!(app.core_state().pings, 1);
}

#[test]
fn about_from_the_tray_menu_shows_version() {
    let version = format!("Version {}", env!("CARGO_PKG_VERSION"));
    let (mut app, _dir) = app();
    assert_eq!(
        app.update(Message::Tray(TrayEvent::Menu("about".into()))),
        [Effect::OpenWindow(WindowKind::About)],
        "only the About window opens"
    );
    let about = open_kind(&mut app, WindowKind::About);
    assert_eq!(app.title(about), "About Stint");
    assert!(find(&app, about, &version), "About shows {version}");
    assert_eq!(
        app.windows.main,
        WindowState::Closed,
        "main window stays closed"
    );
    assert_eq!(
        click(&mut app, about, "Close"),
        [Effect::CloseWindow(about)]
    );
    assert_eq!(app.windows.about, WindowState::Closed);
}

#[test]
fn main_window_has_top_row_and_footer_without_app_commands() {
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    let id = open(&mut app);
    let (icon, status) = ui::status::label(&app.core_state().connectivity, |t| t.to_string());
    for label in [ui::START_BUTTON, &format!("{icon} {status}")] {
        assert!(find(&app, id, label), "{label}");
    }
    for label in [
        "History",
        "Refresh",
        "This month",
        "Settings",
        "About",
        "Quit",
    ] {
        assert!(!find(&app, id, label), "no {label}");
    }
    let mut ui = iced_test::simulator(app.view(id));
    let refresh = ui
        .find(iced::widget::Id::new(ui::REFRESH_ID))
        .unwrap()
        .bounds();
    let start = ui.find(ui::START_BUTTON).unwrap().bounds();
    assert!(
        refresh.x < start.x,
        "reload icon at the left, Start… at the right"
    );
    assert!(
        (refresh.center_y() - start.center_y()).abs() < 2.0,
        "one row"
    );
    drop(ui);
    click(&mut app, id, iced::widget::Id::new(ui::REFRESH_ID));
    assert_eq!(next_command(&mut rx), Command::Refresh);
}

#[test]
fn refresh_is_clickable_with_its_tooltip_below() {
    let (mut app, _dir) = app();
    let id = open(&mut app);
    let size = window_settings(WindowKind::Main).size;
    let mut ui =
        iced_test::Simulator::with_size(crate::ui::style::iced_settings(), size, app.view(id));
    let refresh = ui
        .find(iced::widget::Id::new(ui::REFRESH_ID))
        .unwrap()
        .bounds();
    for dy in [-6.0, 0.0, 6.0] {
        let at = refresh.center() + iced::Vector::new(0.0, dy);
        ui.point_at(at);
        let moved = iced::mouse::Event::CursorMoved { position: at };
        let _ = ui.simulate([iced::Event::Mouse(moved)]);
        let tooltip = ui.find("Refresh").expect("tooltip shown").bounds();
        assert!(tooltip.y >= refresh.y + refresh.height, "icon not covered");
        let _ = ui.simulate([iced::Event::Mouse(moved)]);
        let _ = ui.simulate(iced_test::simulator::click());
        let sent: Vec<_> = ui.drain().collect();
        assert!(matches!(sent[..], [Message::Refresh]), "{dy}: {sent:?}");
    }
}

#[test]
fn start_view_opens_cancels_and_closes_on_start() {
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    let id = open(&mut app);
    assert!(!find(&app, id, "Cancel"));
    click(&mut app, id, ui::START_BUTTON);
    assert!(find(&app, id, "Description"), "start form shown");
    click(&mut app, id, "Cancel");
    assert!(!find(&app, id, "Description"), "cancelled");
    assert!(
        commands(&mut rx)
            .iter()
            .all(|c| !matches!(c, Command::Start { .. })),
        "nothing started"
    );

    click(&mut app, id, ui::START_BUTTON);
    click(&mut app, id, "Start");
    assert!(matches!(next_command(&mut rx), Command::Start { .. }));
    assert!(!find(&app, id, "Description"), "closed after Start");

    // Closing the window closes the Start view and its open value.
    click(&mut app, id, ui::START_BUTTON);
    click(&mut app, id, "No project");
    assert!(find_id(&app, id, ui::inline_edit::NAMES_ID));
    app.update(Message::WindowClosed(id));
    let id = open(&mut app);
    assert!(!find(&app, id, "Description"));
    click(&mut app, id, ui::START_BUTTON);
    assert!(
        !find_id(&app, id, ui::inline_edit::NAMES_ID),
        "value closed"
    );
}

#[test]
fn start_view_takes_the_running_entrys_place() {
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    let id = open(&mut app);
    // Opened from the window: no dialog, the description focused.
    assert_eq!(
        app.update(Message::ShowStart(true)),
        [
            Effect::FocusWindow(id),
            Effect::Focus(ui::start_form::DESCRIPTION_ID)
        ]
    );
    assert!(!app.main_covered());
    {
        let mut ui = iced_test::simulator(app.view(id));
        let refresh = ui
            .find(iced::widget::Id::new(ui::REFRESH_ID))
            .unwrap()
            .bounds();
        let elapsed = ui.find("00:00:00").unwrap().bounds();
        let start = ui.find("Start").unwrap().bounds();
        assert!(
            refresh.x < elapsed.x && elapsed.x < start.x,
            "in the top row"
        );
        assert!(ui.find(ui::START_BUTTON).is_err());
    }
    // Escape (no value open) through the window's root cancels.
    app.update(Message::StartForm(ui::start_form::Msg::Description(
        "planning".into(),
    )));
    let mut ui = iced_test::simulator(app.view(id));
    ui.tap_key(iced::keyboard::Key::Named(
        iced::keyboard::key::Named::Escape,
    ));
    let messages: Vec<_> = ui.into_messages().collect();
    for m in messages {
        app.update(m);
    }
    assert!(!app.start_open);
    assert!(find(&app, id, ui::START_BUTTON));
    assert!(
        !commands(&mut rx)
            .iter()
            .any(|c| matches!(c, Command::Start { .. })),
        "nothing started"
    );
    // Reopened: afresh.
    app.update(Message::ShowStart(true));
    assert_eq!(app.start_form.description, "");
    // While an entry runs, the Start view stands in for it until Cancel.
    let running = tt_core::model::TimeEntry::started(app.now - jiff::SignedDuration::from_mins(5));
    core_state(
        &mut app,
        AppState {
            running: Some(running),
            ..state(vec![])
        },
    );
    app.update(Message::ShowStart(false));
    app.update(Message::Running(ui::running_entry::Msg::StopAt(true)));
    app.update(Message::ShowStart(true));
    assert!(!find(&app, id, "Stop at…") && find(&app, id, "Cancel"));
    click(&mut app, id, "Cancel");
    assert!(find(&app, id, "Stop at…"));
}

#[test]
fn a_dialog_has_the_keys_over_the_start_view() {
    let (mut app, _dir) = app();
    let (id, done) = with_finished_entry(&mut app, tt_core::provider::Capabilities::default());
    app.update(Message::ShowStart(true));
    app.update(Message::StartForm(ui::start_form::Msg::Open(
        ui::start_form::Field::Project,
    )));
    click(&mut app, id, ui::history::row_id("delete", done.id));
    assert!(app.confirm_delete.is_some() && app.start_open);
    assert!(
        !find_id(&app, id, ui::inline_edit::NAMES_ID),
        "the open value closed under the dialog"
    );
    let mut ui = iced_test::simulator(app.view(id));
    // Focused before the dialog came, as when a catch-up offer arrives.
    let _ = ui.click(iced::widget::Id::new(ui::start_form::DESCRIPTION_ID));
    ui.typewrite("x");
    for named in [
        iced::keyboard::key::Named::Enter,
        iced::keyboard::key::Named::Escape,
    ] {
        ui.tap_key(iced::keyboard::Key::Named(named));
    }
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(
        !messages.iter().any(|m| matches!(m, Message::StartForm(_))),
        "the dialog has the keys: {messages:?}"
    );
}

#[test]
fn start_view_before_the_first_state_gets_the_last_used_project() {
    let (mut app, _dir) = app();
    let _rx = with_core(&mut app);
    app.update(Message::ShowStart(true));
    core_state(
        &mut app,
        AppState {
            recent: tt_core::worker::Recent {
                projects: vec!["Website".into()],
                ..tt_core::worker::Recent::default()
            },
            ..AppState::default()
        },
    );
    assert_eq!(app.start_form.project.to_string(), "Website");
}

#[test]
fn start_view_opened_with_the_window_focuses_the_description() {
    let (mut app, _dir) = app();
    let _rx = with_core(&mut app);
    assert_eq!(
        app.update(Message::ShowStart(true)),
        [Effect::OpenWindow(WindowKind::Main)]
    );
    let id = window::Id::unique();
    assert_eq!(
        app.update(Message::WindowOpened(WindowKind::Main, id)),
        [
            Effect::SetWindowIcon(id),
            Effect::DetectTheme,
            Effect::Focus(ui::start_form::DESCRIPTION_ID)
        ]
    );
}

fn find_id(app: &App, id: window::Id, widget: &'static str) -> bool {
    iced_test::simulator(app.view(id))
        .find(iced::widget::Id::new(widget))
        .is_ok()
}

// ---- accounts, onboarding, status ----

use tt_core::model::{Account, Identity, ProviderKind};
use tt_core::provider::{Capabilities, CredentialField, SetupInfo};
use tt_core::registry::ProviderInfo;
use tt_core::sync::connectivity::Connectivity;
use tt_core::worker::{AccountView, Event as CoreEvent, VerifyFailure};

fn fake_info() -> ProviderInfo {
    ProviderInfo {
        kind: ProviderKind::new("fake"),
        setup: SetupInfo {
            display_name: "Fake".into(),
            steps: vec!["Open the admin page".into(), "Create an API key".into()],
            credentials_url: Some("https://fake.example/keys".into()),
            fields: vec![CredentialField {
                key: "api_key".into(),
                label: "API key".into(),
                secret: true,
                url: false,
            }],
        },
        capabilities: Capabilities {
            sync_modes: vec![SyncMode::ClockInOut, SyncMode::HourEntry],
            ..Capabilities::default()
        },
        credential_warnings: tt_core::registry::CredentialCheck::default(),
    }
}

fn state(accounts: Vec<AccountView>) -> AppState {
    AppState {
        providers: vec![fake_info()],
        accounts,
        ..AppState::default()
    }
}

fn account_view(pending: usize, needs_attention: Option<&str>) -> AccountView {
    AccountView {
        account: Account {
            id: AccountId::new(),
            kind: ProviderKind::new("fake"),
            display_name: "Fake".into(),
            identity: Identity {
                person: "Ada".into(),
                organization: "Engines".into(),
                ..Identity::default()
            },
            default_sync_mode: SyncMode::ClockInOut,
            needs_attention: needs_attention.map(str::to_owned),
            created_at: jiff::Timestamp::now(),
        },
        current: true,
        pending,
    }
}

fn core_state(app: &mut App, s: AppState) -> Vec<Effect> {
    app.update(Message::Core(CoreEvent::State(Box::new(s))))
}

/// Clicks a button (by label or widget id) in a window's view and feeds
/// the messages back.
fn click<S>(app: &mut App, id: window::Id, target: S) -> Vec<Effect>
where
    S: iced_test::Selector + Send + std::fmt::Debug,
    S::Output: iced_test::selector::Bounded + Clone + Send + Sync + 'static,
{
    let name = format!("{target:?}");
    let mut ui = iced_test::simulator(app.view(id));
    ui.click(target).unwrap_or_else(|_| panic!("no {name}"));
    let messages: Vec<_> = ui.into_messages().collect();
    messages.into_iter().flat_map(|m| app.update(m)).collect()
}

/// Picks in the account selector (the simulator cannot open a pick list,
/// so the pick is sent as its message).
fn choose(
    app: &mut App,
    id: window::Id,
    owner: Owner,
    choice: ui::settings::AccountChoice,
) -> Vec<Effect> {
    assert!(find(app, id, ui::settings::ACCOUNT_LABEL), "selector shown");
    app.update(Message::ChooseAccount(owner, choice))
}

/// Picks "Add new…" in the account selector.
fn add_new(app: &mut App, id: window::Id, owner: Owner) {
    choose(app, id, owner, ui::settings::AccountChoice::AddNew);
}

/// Picks a provider from the connect drop-down (the simulator cannot open a
/// pick list, so the pick is sent as its message).
fn pick_provider(app: &mut App, id: window::Id, name: &str) {
    assert!(
        find(app, id, ui::connect::PROVIDER_LABEL),
        "drop-down shown"
    );
    let kind = app
        .core_state()
        .providers
        .iter()
        .find(|p| p.setup.display_name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .kind
        .clone();
    let owner = match app.windows.kind_of(id) {
        Some(WindowKind::Settings) => Owner::Settings,
        _ => Owner::Welcome,
    };
    app.update(Message::Connect(owner, connect::Msg::Choose(kind)));
}

fn find(app: &App, id: window::Id, label: &str) -> bool {
    iced_test::simulator(app.view(id)).find(label).is_ok()
}

fn open_kind(app: &mut App, kind: WindowKind) -> window::Id {
    let id = window::Id::unique();
    app.update(Message::WindowOpened(kind, id));
    id
}

#[test]
fn first_launch_without_accounts_opens_welcome_once() {
    let (mut app, _dir) = app();
    let _rx = with_core(&mut app);
    assert_eq!(
        core_state(&mut app, state(vec![])),
        [Effect::OpenWindow(WindowKind::Welcome)]
    );
    assert_eq!(core_state(&mut app, state(vec![])), []);
}

#[test]
fn welcome_not_shown_after_onboarding_or_with_accounts() {
    let dir = tempfile::tempdir().unwrap();
    let mut done = deps(&dir);
    done.settings.onboarding_done = true;
    let mut app = App::new(done);
    let _rx = with_core(&mut app);
    assert_eq!(core_state(&mut app, state(vec![])), []);

    let (mut app, _dir) = self::app();
    let _rx = with_core(&mut app);
    assert_eq!(core_state(&mut app, state(vec![account_view(0, None)])), []);
}

#[test]
fn continue_without_account_finishes_onboarding() {
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    core_state(&mut app, state(vec![]));
    let id = open_kind(&mut app, WindowKind::Welcome);
    assert!(
        !find(&app, id, ui::connect::PROVIDER_LABEL),
        "providers only after Add new…"
    );
    let effects = choose(
        &mut app,
        id,
        Owner::Welcome,
        ui::settings::AccountChoice::Local,
    );
    assert!(effects.contains(&Effect::CloseWindow(id)));
    assert!(app.settings().onboarding_done);
    assert!(matches!(next_command(&mut rx), Command::SaveSettings(s) if s.onboarding_done));
}

#[test]
fn closing_welcome_counts_as_skip() {
    let (mut app, _dir) = app();
    let _rx = with_core(&mut app);
    core_state(&mut app, state(vec![]));
    let id = open_kind(&mut app, WindowKind::Welcome);
    assert_eq!(
        app.update(Message::CloseRequested(id)),
        [Effect::CloseWindow(id)]
    );
    assert!(app.settings().onboarding_done);
    assert_eq!(app.window_state(WindowKind::Welcome), WindowState::Closed);
}

#[test]
fn closing_welcome_while_it_opens_counts_as_skip() {
    let (mut app, _dir) = app();
    let _rx = with_core(&mut app);
    core_state(&mut app, state(vec![]));
    assert_eq!(
        app.window_state(WindowKind::Welcome),
        WindowState::Opening(None)
    );
    let id = window::Id::unique();
    app.window_requested(WindowKind::Welcome, id);
    app.update(Message::CloseRequested(id));
    assert!(app.settings().onboarding_done);
}

#[test]
fn connect_from_welcome_verifies_saves_and_opens_main() {
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    core_state(&mut app, state(vec![]));
    let main = open(&mut app);
    let id = open_kind(&mut app, WindowKind::Welcome);
    add_new(&mut app, id, Owner::Welcome);
    pick_provider(&mut app, id, "Fake");
    assert!(find(&app, id, "1. Open the admin page"));
    assert!(find(&app, id, "https://fake.example/keys"));
    app.update(Message::Connect(
        Owner::Welcome,
        connect::Msg::Field("api_key".into(), "k-1".into()),
    ));
    click(&mut app, id, "Verify");
    assert!(matches!(
        next_command(&mut rx),
        Command::VerifyCredentials { .. }
    ));
    app.update(Message::Core(CoreEvent::Verified {
        kind: ProviderKind::new("fake"),
        result: Ok(Identity {
            person: "Ada".into(),
            organization: "Engines".into(),
            warnings: vec!["Selfies required".into()],
            ..Identity::default()
        }),
    }));
    assert!(find(&app, id, "Connected as Ada · Engines"));
    assert!(find(&app, id, "⚠ Selfies required"));
    click(&mut app, id, "Finish");
    assert!(matches!(
        next_command(&mut rx),
        Command::AddAccount {
            default_sync_mode: SyncMode::ClockInOut,
            ..
        }
    ));
    let effects = app.update(Message::Core(CoreEvent::AccountSaved(AccountId::new())));
    assert!(effects.contains(&Effect::CloseWindow(id)));
    assert!(
        effects.contains(&Effect::FocusWindow(main)),
        "finishing opens the main window"
    );
    assert!(find(&app, main, "Description"), "with the Start view");
    assert!(app.settings().onboarding_done);
}

#[test]
fn start_is_off_while_the_store_is_unreadable() {
    let (mut app, _dir) = app();
    let id = open(&mut app);
    core_state(
        &mut app,
        AppState {
            store_error: Some("newer version".into()),
            ..AppState::default()
        },
    );
    click(&mut app, id, ui::START_BUTTON);
    assert!(!find(&app, id, "Description"), "no Start view");
}

#[test]
fn failed_verification_shows_error_and_back_returns_to_choices() {
    let (mut app, _dir) = app();
    let _rx = with_core(&mut app);
    core_state(&mut app, state(vec![]));
    let id = open_kind(&mut app, WindowKind::Welcome);
    add_new(&mut app, id, Owner::Welcome);
    pick_provider(&mut app, id, "Fake");
    app.update(Message::Connect(
        Owner::Welcome,
        connect::Msg::Field("api_key".into(), "bad".into()),
    ));
    click(&mut app, id, "Verify");
    app.update(Message::Core(CoreEvent::Verified {
        kind: ProviderKind::new("fake"),
        result: Err(VerifyFailure {
            message: "invalid key".into(),
            network: false,
        }),
    }));
    assert!(find(&app, id, "Fake rejected the credentials: invalid key"));
    click(&mut app, id, "Back");
    assert!(find(&app, id, ui::settings::ACCOUNT_LABEL));
}

#[test]
fn settings_add_account_flow() {
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    app.settings.onboarding_done = true;
    core_state(&mut app, state(vec![]));
    let id = open_kind(&mut app, WindowKind::Settings);
    add_new(&mut app, id, Owner::Settings);
    assert!(find(&app, id, ui::connect::PROVIDER_LABEL), "dialog open");
    pick_provider(&mut app, id, "Fake");
    app.update(Message::Connect(
        Owner::Settings,
        connect::Msg::Field("api_key".into(), "k".into()),
    ));
    click(&mut app, id, "Verify");
    assert!(matches!(
        next_command(&mut rx),
        Command::VerifyCredentials { .. }
    ));
    app.update(Message::Core(CoreEvent::Verified {
        kind: ProviderKind::new("fake"),
        result: Ok(Identity::default()),
    }));
    click(&mut app, id, "Finish");
    assert!(matches!(
        next_command(&mut rx),
        Command::AddAccount { replace: None, .. }
    ));
    app.update(Message::Core(CoreEvent::AccountSaved(AccountId::new())));
    assert!(!find(&app, id, "Cancel"), "dialog closed");
}

#[test]
fn settings_add_account_dialog_cancels() {
    let (mut app, _dir) = app();
    let _rx = with_core(&mut app);
    app.settings.onboarding_done = true;
    core_state(&mut app, state(vec![]));
    let id = open_kind(&mut app, WindowKind::Settings);
    assert!(!find(&app, id, ui::connect::PROVIDER_LABEL));
    add_new(&mut app, id, Owner::Settings);
    assert!(find(&app, id, ui::connect::PROVIDER_LABEL));
    click(&mut app, id, "Cancel");
    assert!(!find(&app, id, ui::connect::PROVIDER_LABEL), "closed");
}

#[test]
fn select_account_then_remove_with_confirmation() {
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    app.settings.onboarding_done = true;
    let current = account_view(3, None);
    let mut other = account_view(0, None);
    other.current = false;
    let other_id = other.account.id;
    let other_choice = ui::settings::AccountChoice::of(&other);
    let current_id = current.account.id;
    let current_choice = ui::settings::AccountChoice::of(&current);
    let mut s = state(vec![current, other]);
    s.current = Some(current_id);
    core_state(&mut app, s);
    let id = open_kind(&mut app, WindowKind::Settings);
    assert!(!find(&app, id, "Sync entries…"), "gone");
    choose(&mut app, id, Owner::Settings, current_choice);
    assert_eq!(no_commands(&mut rx), 0, "already selected: no switch");
    choose(&mut app, id, Owner::Settings, other_choice);
    assert_eq!(
        next_command(&mut rx),
        Command::SetCurrentAccount(Some(other_id))
    );
    // Remove acts on the selected (current) account.
    click(&mut app, id, "Remove");
    assert!(find(
        &app,
        id,
        "Remove Fake? 3 unsynced changes will be lost. Entries stay on this computer."
    ));
    assert!(rx.try_recv().is_err(), "nothing removed before confirming");
    click(&mut app, id, "Cancel");
    assert!(rx.try_recv().is_err());
    click(&mut app, id, "Remove");
    app.update(Message::ConfirmRemove(current_id));
    assert_eq!(next_command(&mut rx), Command::RemoveAccount(current_id));
    // Local: no Remove; the local catalog.
    choose(
        &mut app,
        id,
        Owner::Settings,
        ui::settings::AccountChoice::Local,
    );
    assert_eq!(next_command(&mut rx), Command::SetCurrentAccount(None));
    let mut local = state(vec![]);
    local.current = None;
    core_state(&mut app, local);
    assert!(!find(&app, id, "Remove"));
    assert!(find(&app, id, "Local catalog"));
}

#[test]
fn settings_show_account_warnings() {
    let (mut app, _dir) = app();
    let _rx = with_core(&mut app);
    app.settings.onboarding_done = true;
    let mut view = account_view(0, None);
    view.account.identity.warnings = vec!["Your role is Employee".into()];
    core_state(&mut app, state(vec![view]));
    let id = open_kind(&mut app, WindowKind::Settings);
    assert!(find(&app, id, "⚠ Your role is Employee"));
}

#[test]
fn needs_attention_badge_and_reconnect() {
    let (mut app, _dir) = app();
    let _rx = with_core(&mut app);
    app.settings.onboarding_done = true;
    let view = account_view(0, Some("token revoked"));
    let account = view.account.id;
    core_state(&mut app, state(vec![view]));
    let id = open_kind(&mut app, WindowKind::Settings);
    assert!(find(&app, id, "⚠ Needs attention: token revoked"));
    click(&mut app, id, "Enter new credentials");
    assert_eq!(
        app.settings_flow.as_ref().and_then(|f| f.replace),
        Some(account)
    );
}

#[test]
fn remove_sits_right_of_the_account_selector() {
    let (mut app, _dir) = app();
    let _rx = with_core(&mut app);
    app.settings.onboarding_done = true;
    let account = account_view(0, None);
    let mut s = state(vec![account.clone()]);
    s.accounts[0].current = true;
    s.current = Some(account.account.id);
    core_state(&mut app, s);
    let id = open_kind(&mut app, WindowKind::Settings);
    let mut ui = iced_test::simulator(app.view(id));
    let label = ui.find(ui::settings::ACCOUNT_LABEL).unwrap().bounds();
    let remove = ui.find("Remove").unwrap().bounds();
    assert!(
        (remove.center_y() - label.center_y()).abs() < 1.0 && remove.x > label.x + 150.0,
        "Remove on the selector's line, after it: {remove:?}"
    );
    assert!(ui.find("Refresh catalog").is_err());
    assert!(ui.find("Local catalog").is_err(), "only for Local");
}

#[test]
fn status_bar_retry_and_auth_click() {
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    app.settings.onboarding_done = true;
    let id = open(&mut app);
    let since = jiff::Timestamp::now();
    core_state(
        &mut app,
        AppState {
            connectivity: Connectivity::Offline { since, pending: 2 },
            ..state(vec![])
        },
    );
    let (icon, text) = ui::status::label(&app.core_state().connectivity, |t| {
        ui::TimeFormat::default().clock(t)
    });
    click(&mut app, id, format!("{icon} {text}"));
    assert_eq!(next_command(&mut rx), Command::RetryNow);
}

#[test]
fn catch_up_question_in_main_window() {
    use tt_core::sync::catchup::CatchUpPlan;
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    app.settings.onboarding_done = true;
    let id = open(&mut app);
    let plan = CatchUpPlan {
        account: AccountId::new(),
        new: vec![tt_core::model::EntryId::new(); 2],
        ..CatchUpPlan::default()
    };
    core_state(
        &mut app,
        AppState {
            catch_up: Some(worker::CatchUpOffer {
                provider: "Fake".into(),
                plan,
            }),
            ..state(vec![])
        },
    );
    assert!(find(&app, id, "Sync 2 entries to Fake?"));
    click(&mut app, id, "Sync");
    assert_eq!(
        next_command(&mut rx),
        Command::CatchUp {
            include_unmatched: true
        }
    );
    click(&mut app, id, "Not now");
    assert_eq!(next_command(&mut rx), Command::DismissCatchUp);
    // Dismissed: the footer shows the count and asks again on a click.
    core_state(
        &mut app,
        AppState {
            catch_up_waiting: 2,
            provider_name: "Fake".into(),
            ..state(vec![])
        },
    );
    click(&mut app, id, "2 entries not in Fake");
    assert_eq!(next_command(&mut rx), Command::OfferCatchUp);
    core_state(&mut app, state(vec![]));
    assert!(!find(&app, id, "2 entries not in Fake"), "none waiting");
}

#[test]
fn no_welcome_when_store_is_unreadable() {
    let (mut app, _dir) = app();
    let _rx = with_core(&mut app);
    let s = AppState {
        store_error: Some("newer version".into()),
        ..state(vec![])
    };
    assert_eq!(core_state(&mut app, s), []);
}

#[test]
fn jibble_connect_requires_both_fields_and_shows_policy_warnings() {
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    core_state(
        &mut app,
        AppState {
            providers: crate::providers().providers(),
            ..AppState::default()
        },
    );
    let id = open_kind(&mut app, WindowKind::Welcome);
    add_new(&mut app, id, Owner::Welcome);
    pick_provider(&mut app, id, "Jibble");
    assert!(find(&app, id, "Client ID"));
    assert!(find(&app, id, "Client secret"));
    // Only the client ID: Verify does nothing.
    app.update(Message::Connect(
        Owner::Welcome,
        connect::Msg::Field("client_id".into(), "id".into()),
    ));
    click(&mut app, id, "Verify");
    assert!(rx.try_recv().is_err(), "not verified without a secret");
    app.update(Message::Connect(
        Owner::Welcome,
        connect::Msg::Field("client_secret".into(), "s".into()),
    ));
    click(&mut app, id, "Verify");
    assert!(
        matches!(next_command(&mut rx), Command::VerifyCredentials { kind, .. } if kind.as_str() == "jibble")
    );
    app.update(Message::Core(CoreEvent::Verified {
        kind: ProviderKind::new("jibble"),
        result: Ok(Identity {
            person: "Ada".into(),
            organization: "Org".into(),
            warnings: vec!["Your organization requires a selfie or face check to clock in, so clock in/out from Stint may be rejected. Hour entry mode avoids this.".into()],
            ..Identity::default()
        }),
    }));
    assert!(find(
        &app,
        id,
        "⚠ Your organization requires a selfie or face check to clock in, so clock in/out from Stint may be rejected. Hour entry mode avoids this."
    ));
    // Clock in/out and hour entries: the mode selector shows.
    assert!(find(&app, id, "Default sync mode"));
}

#[test]
fn solidtime_connect_asks_for_the_organization_before_saving() {
    use tt_core::model::{ORGANIZATION_KEY, OrganizationChoice};
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    core_state(
        &mut app,
        AppState {
            providers: crate::providers().providers(),
            ..AppState::default()
        },
    );
    let id = open_kind(&mut app, WindowKind::Welcome);
    add_new(&mut app, id, Owner::Welcome);
    pick_provider(&mut app, id, "solidtime");
    assert!(find(&app, id, "Server URL"));
    assert!(find(&app, id, "API token"));
    assert!(find(
        &app,
        id,
        "3. Copy the token right away: solidtime shows it only once."
    ));
    for (key, value) in [("server", "https://app.solidtime.io"), ("token", "t")] {
        app.update(Message::Connect(
            Owner::Welcome,
            connect::Msg::Field(key.into(), value.into()),
        ));
    }
    click(&mut app, id, "Verify");
    assert!(
        matches!(next_command(&mut rx), Command::VerifyCredentials { kind, .. } if kind.as_str() == "solidtime")
    );
    let org = |id: &str, name: &str| OrganizationChoice {
        id: id.into(),
        name: name.into(),
        warnings: Vec::new(),
    };
    app.update(Message::Core(CoreEvent::Verified {
        kind: ProviderKind::new("solidtime"),
        result: Ok(Identity {
            person: "Ada".into(),
            organizations: vec![org("o1", "Acme"), org("o2", "Side Org")],
            ..Identity::default()
        }),
    }));
    assert!(find(&app, id, "Connected as Ada"));
    assert!(find(&app, id, "Organization"));
    click(&mut app, id, "Finish");
    assert!(rx.try_recv().is_err(), "not saved without an organization");
    app.update(Message::Connect(
        Owner::Welcome,
        connect::Msg::Organization(org("o2", "Side Org")),
    ));
    click(&mut app, id, "Finish");
    let Command::AddAccount {
        credentials,
        identity,
        ..
    } = next_command(&mut rx)
    else {
        panic!("account not added");
    };
    assert_eq!(
        credentials.get(ORGANIZATION_KEY).map(String::as_str),
        Some("o2")
    );
    assert_eq!(identity.organization, "Side Org");
}

#[test]
fn clockify_connect_asks_for_the_key_and_a_workspace_without_a_mode_picker() {
    use tt_core::model::{ORGANIZATION_KEY, OrganizationChoice};
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    core_state(
        &mut app,
        AppState {
            providers: crate::providers().providers(),
            ..AppState::default()
        },
    );
    let id = open_kind(&mut app, WindowKind::Welcome);
    add_new(&mut app, id, Owner::Welcome);
    pick_provider(&mut app, id, "Clockify");
    assert!(find(&app, id, "API key"));
    app.update(Message::Connect(
        Owner::Welcome,
        connect::Msg::Field("api_key".into(), "k".into()),
    ));
    click(&mut app, id, "Verify");
    assert!(
        matches!(next_command(&mut rx), Command::VerifyCredentials { kind, .. } if kind.as_str() == "clockify")
    );
    let ws = |id: &str, name: &str| OrganizationChoice {
        id: id.into(),
        name: name.into(),
        warnings: Vec::new(),
    };
    app.update(Message::Core(CoreEvent::Verified {
        kind: ProviderKind::new("clockify"),
        result: Ok(Identity {
            person: "Ada".into(),
            organizations: vec![ws("global:w1", "Acme"), ws("global:w2", "Side Project")],
            ..Identity::default()
        }),
    }));
    assert!(find(&app, id, "Connected as Ada"));
    assert!(
        !find(&app, id, "Default sync mode"),
        "one sync mode: no picker"
    );
    app.update(Message::Connect(
        Owner::Welcome,
        connect::Msg::Organization(ws("global:w1", "Acme")),
    ));
    click(&mut app, id, "Finish");
    let Command::AddAccount {
        credentials,
        identity,
        default_sync_mode,
        ..
    } = next_command(&mut rx)
    else {
        panic!("account not added");
    };
    assert_eq!(
        credentials.get(ORGANIZATION_KEY).map(String::as_str),
        Some("global:w1")
    );
    assert_eq!(identity.organization, "Acme");
    assert_eq!(default_sync_mode, tt_core::model::SyncMode::Timer);
}

#[test]
fn toggl_connect_asks_for_the_workspace_before_saving() {
    use tt_core::model::{ORGANIZATION_KEY, OrganizationChoice};
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    core_state(
        &mut app,
        AppState {
            providers: crate::providers().providers(),
            ..AppState::default()
        },
    );
    let id = open_kind(&mut app, WindowKind::Welcome);
    add_new(&mut app, id, Owner::Welcome);
    pick_provider(&mut app, id, "Toggl");
    assert!(find(&app, id, "API key"));
    assert!(find(
        &app,
        id,
        "1. In Toggl, open Profile settings and go to the API key section."
    ));
    app.update(Message::Connect(
        Owner::Welcome,
        connect::Msg::Field("token".into(), "t".into()),
    ));
    click(&mut app, id, "Verify");
    assert!(
        matches!(next_command(&mut rx), Command::VerifyCredentials { kind, .. } if kind.as_str() == "toggl")
    );
    let workspace = |id: &str, name: &str| OrganizationChoice {
        id: id.into(),
        name: name.into(),
        warnings: Vec::new(),
    };
    app.update(Message::Core(CoreEvent::Verified {
        kind: ProviderKind::new("toggl"),
        result: Ok(Identity {
            person: "Acme".into(),
            organizations: vec![
                workspace("9:71", "Studio"),
                workspace("9:72", "Side Projects"),
            ],
            ..Identity::default()
        }),
    }));
    assert!(find(&app, id, "Connected as Acme"));
    click(&mut app, id, "Finish");
    assert!(rx.try_recv().is_err(), "not saved without a workspace");
    app.update(Message::Connect(
        Owner::Welcome,
        connect::Msg::Organization(workspace("9:72", "Side Projects")),
    ));
    click(&mut app, id, "Finish");
    let Command::AddAccount {
        credentials,
        identity,
        ..
    } = next_command(&mut rx)
    else {
        panic!("account not added");
    };
    assert_eq!(
        credentials.get(ORGANIZATION_KEY).map(String::as_str),
        Some("9:72")
    );
    assert_eq!(identity.organization, "Side Projects");
}

#[test]
fn kimai_connect_takes_url_and_token_and_warns_about_plain_http() {
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    core_state(
        &mut app,
        AppState {
            providers: crate::providers().providers(),
            ..AppState::default()
        },
    );
    let id = open_kind(&mut app, WindowKind::Welcome);
    add_new(&mut app, id, Owner::Welcome);
    pick_provider(&mut app, id, "Kimai");
    assert!(find(&app, id, "Server URL"));
    assert!(find(&app, id, "API token"));
    assert!(find(
        &app,
        id,
        "3. Copy the token right away: Kimai shows it only once."
    ));
    app.update(Message::Connect(
        Owner::Welcome,
        connect::Msg::Field("server".into(), "http://kimai.lan".into()),
    ));
    let warning = format!("⚠ {}", tt_core::http::UNENCRYPTED_WARNING);
    assert!(
        find(&app, id, &warning),
        "warned while typing, before Verify"
    );
    click(&mut app, id, "Verify");
    assert!(rx.try_recv().is_err(), "not verified without a token");
    app.update(Message::Connect(
        Owner::Welcome,
        connect::Msg::Field("token".into(), "t".into()),
    ));
    click(&mut app, id, "Verify");
    assert!(
        matches!(next_command(&mut rx), Command::VerifyCredentials { kind, .. } if kind.as_str() == "kimai")
    );
    app.update(Message::Core(CoreEvent::Verified {
        kind: ProviderKind::new("kimai"),
        result: Ok(Identity {
            person: "Ada".into(),
            organization: "kimai.lan".into(),
            warnings: vec![tt_core::http::UNENCRYPTED_WARNING.into()],
            ..Identity::default()
        }),
    }));
    assert!(find(&app, id, "Connected as Ada · kimai.lan"));
    // Shown before Finish: saving confirms it.
    assert!(find(
        &app,
        id,
        &format!("⚠ {}", tt_core::http::UNENCRYPTED_WARNING)
    ));
    click(&mut app, id, "Finish");
    let Command::AddAccount { credentials, .. } = next_command(&mut rx) else {
        panic!("account not added");
    };
    assert_eq!(
        credentials.get("server").map(String::as_str),
        Some("http://kimai.lan")
    );
}

#[test]
fn start_and_stop_from_the_main_window_reach_core() {
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    app.settings.onboarding_done = true;
    let id = open(&mut app);
    core_state(&mut app, state(vec![]));
    click(&mut app, id, ui::START_BUTTON);
    click(&mut app, id, "Start");
    assert!(matches!(
        next_command(&mut rx),
        Command::Start { mode: None, .. }
    ));
    let running = tt_core::model::TimeEntry::started(app.now - jiff::SignedDuration::from_mins(5));
    let start = running.start;
    core_state(
        &mut app,
        AppState {
            running: Some(running),
            ..state(vec![])
        },
    );
    app.now = start + jiff::SignedDuration::from_mins(5);
    assert!(find(&app, id, "00:05:00"), "elapsed shown");
    assert!(!find(&app, id, ui::START_BUTTON), "Stop instead of Start…");
    assert!(find(&app, id, "Stop at…"));
    click(&mut app, id, "Stop");
    assert_eq!(next_command(&mut rx), Command::Stop { end: None });
}

#[test]
fn form_input_uses_the_current_time() {
    let (mut app, _dir) = app();
    // Between minute ticks `now` would otherwise lag behind.
    app.now = jiff::Timestamp::UNIX_EPOCH;
    app.update(Message::StartForm(ui::start_form::Msg::Description(
        "x".into(),
    )));
    assert!(app.now > jiff::Timestamp::UNIX_EPOCH);
}

#[test]
fn stop_at_input_closes_when_the_running_entry_changes() {
    let (mut app, _dir) = app();
    let first = tt_core::model::TimeEntry::started(app.now - jiff::SignedDuration::from_mins(5));
    core_state(
        &mut app,
        AppState {
            running: Some(first.clone()),
            ..state(vec![])
        },
    );
    app.update(Message::Running(ui::running_entry::Msg::StopAt(true)));
    core_state(
        &mut app,
        AppState {
            running: Some(first),
            pings: 1,
            ..state(vec![])
        },
    );
    assert!(
        app.running_view.stop_at.is_some(),
        "same entry keeps the input"
    );
    let second = tt_core::model::TimeEntry::started(app.now);
    core_state(
        &mut app,
        AppState {
            running: Some(second),
            ..state(vec![])
        },
    );
    assert!(app.running_view.stop_at.is_none());
}

#[test]
fn running_entry_stays_above_the_history() {
    let (mut app, _dir) = app();
    app.settings.onboarding_done = true;
    let id = open(&mut app);
    let now = app.now;
    let mut done = tt_core::model::TimeEntry::started(now - jiff::SignedDuration::from_mins(90));
    done.end = Some(now - jiff::SignedDuration::from_mins(60));
    done.description = "finished one".into();
    let mut running = tt_core::model::TimeEntry::started(now - jiff::SignedDuration::from_mins(5));
    running.description = "running one".into();
    core_state(
        &mut app,
        AppState {
            running: Some(running),
            history: std::sync::Arc::new(vec![done]),
            ..state(vec![])
        },
    );
    let mut ui = iced_test::simulator(app.view(id));
    let running_y = ui.find("running one").unwrap().bounds().y;
    let finished_y = ui.find("finished one").unwrap().bounds().y;
    assert!(running_y < finished_y, "running entry first");
    assert!(ui.find("00:05:00").is_ok(), "elapsed time shown");
}

/// Commands other than window notices sent so far.
fn no_commands(rx: &mut tokio::sync::mpsc::UnboundedReceiver<Command>) -> usize {
    commands(rx).len()
}

/// Commands other than window notices sent so far.
fn commands(rx: &mut tokio::sync::mpsc::UnboundedReceiver<Command>) -> Vec<Command> {
    std::iter::from_fn(|| rx.try_recv().ok())
        .filter(|c| !matches!(c, Command::WindowOpened | Command::WindowClosed))
        .collect()
}

/// A snapshot with an entry for `project` running since `start`.
fn running_since(start: jiff::Timestamp, project: &str) -> AppState {
    let mut entry = tt_core::model::TimeEntry::started(start);
    entry.project = Some(project.into());
    AppState {
        running: Some(entry),
        ..AppState::default()
    }
}

#[test]
fn reopening_the_window_on_another_day_moves_the_rows_to_yesterday() {
    let (mut app, _dir) = app();
    let _rx = with_core(&mut app);
    let id = open(&mut app);
    let _first = yesterday_entries(&mut app, 1);
    // As left when the window closed the day before.
    let before = app
        .now
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .yesterday()
        .unwrap()
        .timestamp();
    let time = app.options.time_format;
    app.history.refresh(&app.core_state, before, time);
    assert!(!find(&app, id, "Yesterday"));
    app.update(Message::WindowOpened(WindowKind::Main, id));
    assert!(find(&app, id, "Yesterday"));
}

#[test]
fn todays_total_below_the_running_entry_grows_with_it() {
    let (mut app, _dir) = app();
    let _rx = with_core(&mut app);
    let id = open(&mut app);
    // Noon: the entry started today at any time of day.
    let tz = jiff::tz::TimeZone::system();
    let today = tt_core::history::local_date(app.now, &tz);
    let noon = today
        .at(12, 0, 0, 0)
        .to_zoned_datetime(tz)
        .unwrap()
        .timestamp();
    let start = noon - jiff::SignedDuration::from_mins(60);
    let mut finished =
        tt_core::model::TimeEntry::started(start - jiff::SignedDuration::from_mins(210));
    finished.end = Some(start);
    core_state(
        &mut app,
        AppState {
            history: std::sync::Arc::new(vec![finished]),
            ..running_since(start, "Website")
        },
    );
    app.now = noon;
    {
        let mut ui = iced_test::simulator(app.view(id));
        let mut y = |text: &str| ui.find(text).unwrap().bounds().y;
        assert!(y("Website") < y("Today"));
        assert!((y("04:30:00") - y("Today")).abs() < 0.5, "03:30 + 01:00");
    }
    app.now += jiff::SignedDuration::from_secs(1);
    assert!(find(&app, id, "04:30:01"));
}

/// The main window with one finished entry in the history.
fn with_finished_entry(
    app: &mut App,
    capabilities: tt_core::provider::Capabilities,
) -> (window::Id, tt_core::model::TimeEntry) {
    let start = app.now - jiff::SignedDuration::from_mins(90);
    with_finished_entry_at(app, capabilities, start)
}

/// A finished 30-minute entry from `start`.
fn with_finished_entry_at(
    app: &mut App,
    capabilities: tt_core::provider::Capabilities,
    start: jiff::Timestamp,
) -> (window::Id, tt_core::model::TimeEntry) {
    app.settings.onboarding_done = true;
    let id = open(app);
    let mut done = tt_core::model::TimeEntry::started(start);
    done.end = Some(start + jiff::SignedDuration::from_mins(30));
    done.description = "finished one".into();
    core_state(
        app,
        AppState {
            history: std::sync::Arc::new(vec![done.clone()]),
            capabilities,
            provider_name: "Jibble".into(),
            ..state(vec![])
        },
    );
    (id, done)
}

#[test]
fn delete_asks_first() {
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    let (id, done) = with_finished_entry(&mut app, tt_core::provider::Capabilities::default());
    let delete = ui::history::row_id("delete", done.id);
    click(&mut app, id, delete.clone());
    assert!(find(&app, id, "Delete finished one?"));
    let time = app.options.time_format;
    for line in [
        format!("Start: {}", time.date_time(done.start)),
        format!("End: {}", time.date_time(done.end.unwrap())),
        "Duration: 00:30:00".to_owned(),
    ] {
        assert!(find(&app, id, &line), "{line}");
    }
    assert!(
        !find(
            &app,
            id,
            "It is removed here at once and at the provider when it syncs."
        ),
        "no help text about the provider"
    );
    click(&mut app, id, "Cancel");
    assert!(!find(&app, id, "Delete finished one?"));
    assert_eq!(no_commands(&mut rx), 0, "cancel sends nothing");
    click(&mut app, id, delete);
    app.update(Message::ConfirmDelete(true));
    assert_eq!(
        next_command(&mut rx),
        Command::Change(Change::Delete(done.id))
    );
    assert!(!find(&app, id, "Delete finished one?"));
}

#[test]
fn edit_and_delete_are_disabled_when_the_provider_cannot() {
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    let caps = tt_core::provider::Capabilities {
        edit: false,
        delete: false,
        ..Default::default()
    };
    let (id, done) = with_finished_entry(&mut app, caps);
    click(&mut app, id, ui::history::row_id("row", done.id));
    click(&mut app, id, "finished one");
    click(&mut app, id, ui::history::row_id("delete", done.id));
    assert!(app.inline.is_none(), "no editor");
    assert!(!find(&app, id, "Delete finished one?"));
    assert_eq!(no_commands(&mut rx), 0);
}

/// Clicks the widget `input` and presses `key` there; feeds the messages back.
fn key_in(app: &mut App, id: window::Id, input: &'static str, key: Named) {
    let mut ui = iced_test::simulator(app.view(id));
    ui.click(iced::widget::Id::new(input)).expect("input shown");
    ui.tap_key(Key::Named(key));
    let messages: Vec<_> = ui.into_messages().collect();
    for m in messages {
        app.update(m);
    }
}

/// Core's preview for the last asked values, without linked changes or
/// overlap unless given.
fn answer_preview(
    app: &mut App,
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<Command>,
    linked: Vec<tt_core::edit::LinkedChange>,
    overlap: Option<tt_core::edit::Overlap>,
) -> tt_core::model::TimeEntry {
    let Some(Command::PreviewEdit { entry, mode }) = commands(rx).into_iter().last() else {
        panic!("no preview asked")
    };
    app.update(Message::Core(worker::Event::EditPreview(
        tt_core::edit::EditPreview {
            id: entry.id,
            start: entry.start,
            end: entry.end,
            mode,
            linked,
            overlap,
        },
    )));
    entry
}

#[test]
fn editing_the_running_start_updates_elapsed_time() {
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    app.settings.onboarding_done = true;
    let id = open(&mut app);
    let start = app.now - jiff::SignedDuration::from_mins(5);
    let running = tt_core::model::TimeEntry::started(start);
    core_state(
        &mut app,
        AppState {
            running: Some(running.clone()),
            ..state(vec![])
        },
    );
    let since = format!("since {}", app.options.time_format.clock(start));
    let effects = click(&mut app, id, since.as_str());
    assert!(effects.contains(&Effect::Focus(ui::inline_edit::START_TIME_ID)));
    assert!(!find(&app, id, "Edit entry"), "no dialog");
    let earlier = ui::time_input::TimeInput::local(start - jiff::SignedDuration::from_mins(15));
    app.update(Message::Inline(ui::inline_edit::Msg::Start(
        ui::time_input::Msg::Date(earlier.date),
    )));
    app.update(Message::Inline(ui::inline_edit::Msg::Start(
        ui::time_input::Msg::Time(earlier.time),
    )));
    let asked = answer_preview(&mut app, &mut rx, vec![], None);
    key_in(&mut app, id, ui::inline_edit::START_TIME_ID, Named::Enter);
    let Command::Change(Change::Edit { entry: saved, .. }) = next_command(&mut rx) else {
        panic!("no edit")
    };
    assert_eq!((saved.start, saved.end), (asked.start, None));
    assert!(app.inline.is_none(), "closed after Enter");
    core_state(
        &mut app,
        AppState {
            running: Some(saved.clone()),
            ..state(vec![])
        },
    );
    app.now = start + jiff::SignedDuration::from_mins(5);
    let elapsed = tt_core::timer::format_hms(app.now.duration_since(saved.start));
    assert!(elapsed.starts_with("00:2"), "about 20 minutes: {elapsed}");
    assert!(find(&app, id, &elapsed));
    // Stopped elsewhere (tray, hotkey) while its start is open: closed.
    click(&mut app, id, elapsed.as_str());
    assert!(app.inline.is_some());
    let mut stopped = saved;
    stopped.end = Some(app.now);
    core_state(
        &mut app,
        AppState {
            history: vec![stopped].into(),
            ..state(vec![])
        },
    );
    assert!(
        app.inline.is_none(),
        "a running entry's editor does not fit it"
    );
}

#[test]
fn description_in_place_enter_saves_escape_and_click_away_roll_back() {
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    let (id, done) = with_finished_entry(&mut app, tt_core::provider::Capabilities::default());
    let description = || iced::widget::Id::new(ui::inline_edit::DESCRIPTION_ID);
    // Escape: closed, nothing saved.
    let effects = click(&mut app, id, "finished one");
    assert!(effects.contains(&Effect::Focus(ui::inline_edit::DESCRIPTION_ID)));
    app.update(Message::Inline(ui::inline_edit::Msg::Description(
        "changed".into(),
    )));
    key_in(&mut app, id, ui::inline_edit::DESCRIPTION_ID, Named::Escape);
    assert!(app.inline.is_none());
    assert!(find(&app, id, "finished one"), "old value shown");
    // A click elsewhere (the reload icon) closes it too.
    click(&mut app, id, "finished one");
    app.update(Message::Inline(ui::inline_edit::Msg::Description(
        "changed".into(),
    )));
    click(&mut app, id, iced::widget::Id::new(ui::REFRESH_ID));
    assert!(app.inline.is_none(), "click away rolls back");
    assert_eq!(commands(&mut rx), [Command::Refresh], "nothing saved");
    // A click inside the edited row keeps it open.
    click(&mut app, id, "finished one");
    let mut sim = iced_test::simulator(app.view(id));
    sim.click(description()).unwrap();
    let messages: Vec<_> = sim.into_messages().collect();
    assert!(messages.is_empty(), "{messages:?}");
    // Enter: saved through the sync queue.
    app.update(Message::Inline(ui::inline_edit::Msg::Description(
        " changed ".into(),
    )));
    key_in(&mut app, id, ui::inline_edit::DESCRIPTION_ID, Named::Enter);
    let Command::Change(Change::Edit { entry, linked, .. }) = next_command(&mut rx) else {
        panic!("no edit")
    };
    assert_eq!((entry.id, entry.description.as_str()), (done.id, "changed"));
    assert_eq!(linked, []);
    assert!(app.inline.is_none());
}

#[test]
fn a_refused_edit_reopens_in_place() {
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    let (id, done) = with_finished_entry(&mut app, tt_core::provider::Capabilities::default());
    click(&mut app, id, "finished one");
    app.update(Message::Inline(ui::inline_edit::Msg::Description(
        "typed".into(),
    )));
    app.update(Message::Inline(ui::inline_edit::Msg::Accept));
    assert!(matches!(
        next_command(&mut rx),
        Command::Change(Change::Edit { .. })
    ));
    assert!(app.inline.is_none());
    let effects = app.update(Message::Core(worker::Event::Notice(
        "Other entries changed meanwhile; check the edit again.".into(),
    )));
    assert!(effects.contains(&Effect::Focus(ui::inline_edit::DESCRIPTION_ID)));
    let mut sim = iced_test::simulator(app.view(id));
    assert!(
        sim.find("Other entries changed meanwhile; check the edit again.")
            .is_ok()
    );
    assert!(sim.find("typed").is_ok(), "reopened with the user's value");
    drop(sim);
    // An accepted edit (a new snapshot) does not come back.
    key_in(&mut app, id, ui::inline_edit::DESCRIPTION_ID, Named::Escape);
    assert!(app.inline.is_none());
    // Refused while another value is open: that one stays.
    click(&mut app, id, "finished one");
    app.update(Message::Inline(ui::inline_edit::Msg::Description(
        "again".into(),
    )));
    app.update(Message::Inline(ui::inline_edit::Msg::Accept));
    next_command(&mut rx);
    let end = app.options.time_format.clock(done.end.unwrap());
    click(&mut app, id, end.as_str());
    rx.try_recv().ok(); // its preview request
    let open = app.inline.as_ref().map(|e| e.dismissal.serial);
    app.update(Message::Core(worker::Event::Notice("refused".into())));
    assert_eq!(app.inline.as_ref().map(|e| e.dismissal.serial), open);
}

#[test]
fn time_edits_show_overlap_and_linked_changes_in_place() {
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    // Yesterday 12:30: the edited times never cross midnight.
    let tz = jiff::tz::TimeZone::system();
    let start = app
        .now
        .to_zoned_datetime(tz.clone())
        .date()
        .yesterday()
        .unwrap()
        .at(12, 30, 0, 0)
        .to_zoned_datetime(tz)
        .unwrap()
        .timestamp();
    let (id, done) =
        with_finished_entry_at(&mut app, tt_core::provider::Capabilities::default(), start);
    let time = app.options.time_format;
    let end = done.end.unwrap();
    click(&mut app, id, time.clock(end).as_str());
    let later = ui::time_input::TimeInput::local(end + jiff::SignedDuration::from_mins(10));
    app.update(Message::Inline(ui::inline_edit::Msg::End(
        ui::time_input::Msg::Time(later.time.clone()),
    )));
    // The next entry starts 5 minutes after this one ended: overlap.
    let next_start = end + jiff::SignedDuration::from_mins(5);
    let overlap = tt_core::edit::Overlap {
        label: "Next one".into(),
        other_start: next_start,
        other_end: Some(next_start + jiff::SignedDuration::from_mins(30)),
        adjusted: (done.start, Some(next_start)),
        allowed: true,
    };
    answer_preview(&mut app, &mut rx, vec![], Some(overlap));
    let warning = format!(
        "This overlaps Next one ({} – {}).",
        time.clock(next_start),
        time.clock(next_start + jiff::SignedDuration::from_mins(30))
    );
    assert!(find(&app, id, &warning), "under the row");
    assert!(find(&app, id, "Save anyway"));
    key_in(&mut app, id, ui::inline_edit::END_TIME_ID, Named::Enter);
    assert_eq!(
        no_commands(&mut rx),
        0,
        "Enter does not save over an overlap"
    );
    click(&mut app, id, "Adjust");
    let adjusted = answer_preview(&mut app, &mut rx, vec![], None);
    assert_eq!(adjusted.end, Some(next_start), "moved to the boundary");
    // Jibble's shared punch: the previous entry moves with this start.
    click(&mut app, id, "Cancel");
    assert!(app.inline.is_none());
    click(&mut app, id, time.clock(done.start).as_str());
    let earlier =
        ui::time_input::TimeInput::local(done.start - jiff::SignedDuration::from_mins(15));
    app.update(Message::Inline(ui::inline_edit::Msg::Start(
        ui::time_input::Msg::Time(earlier.time.clone()),
    )));
    let new_start = earlier.parse("start").unwrap();
    let previous = tt_core::edit::LinkedChange {
        id: tt_core::model::EntryId::new(),
        label: "Project A".into(),
        start: (
            done.start - jiff::SignedDuration::from_hours(1),
            done.start - jiff::SignedDuration::from_hours(1),
        ),
        end: (Some(done.start), Some(new_start)),
    };
    answer_preview(&mut app, &mut rx, vec![previous.clone()], None);
    let line = format!(
        "Project A will end at {} instead of {}.",
        time.clock(new_start),
        time.clock(done.start)
    );
    assert!(find(&app, id, &line), "shared boundary shown before saving");
    key_in(&mut app, id, ui::inline_edit::START_TIME_ID, Named::Enter);
    let Command::Change(Change::Edit { entry, linked, .. }) = next_command(&mut rx) else {
        panic!("no edit")
    };
    assert_eq!((entry.start, linked), (new_start, vec![previous]));
}

#[test]
fn status_sits_at_the_right_of_the_footer() {
    let (mut app, _dir) = app();
    let id = open(&mut app);
    let mut ui = iced_test::Simulator::with_size(
        crate::ui::style::iced_settings(),
        iced::Size::new(800.0, 600.0),
        app.view(id),
    );
    let (icon, label) = ui::status::label(&app.core_state.connectivity, |t| {
        app.options.time_format.clock(t)
    });
    let bounds = ui
        .find(format!("{icon} {label}"))
        .expect("status shown")
        .bounds();
    assert!(
        bounds.x + bounds.width > 800.0 - ui::style::STYLE.padding - 2.0,
        "{bounds:?}"
    );
}

/// A finished "Intranet" entry with a project-scoped "Review" activity, and
/// a catalog with Acme / Website too.
fn with_catalog_entry(app: &mut App) -> (window::Id, tt_core::model::TimeEntry) {
    use tt_core::model::{Activity, Catalog, Client, Project};
    let (id, mut done) = with_finished_entry(app, tt_core::provider::Capabilities::default());
    done.project = Some("Intranet".into());
    done.activity = Some("Review".into());
    let project = |id: &str, name: &str, client: Option<&str>| Project {
        id: id.into(),
        name: name.into(),
        client_id: client.map(Into::into),
        archived: false,
        color: None,
    };
    let catalog = Catalog {
        clients: vec![Client {
            id: "c1".into(),
            name: "Acme".into(),
            archived: false,
            color: None,
        }],
        projects: vec![
            project("p1", "Website", Some("c1")),
            project("p2", "Intranet", None),
        ],
        activities: vec![Activity {
            id: "a1".into(),
            name: "Review".into(),
            project_id: Some("p2".into()),
            archived: false,
        }],
        break_types: vec![],
    };
    let mut s = app.core_state().clone();
    s.history = std::sync::Arc::new(vec![done.clone()]);
    s.catalog = std::sync::Arc::new(catalog);
    core_state(app, s);
    (id, done)
}

/// Opens the inline drop-down from the names label, types `typed` into it
/// and presses `key`; feeds the messages back.
fn inline_names(app: &mut App, id: window::Id, label: &str, typed: &str, key: Named) {
    let effects = click(app, id, label);
    assert!(
        effects.contains(&Effect::Focus(ui::inline_edit::NAMES_ID)),
        "the drop-down takes focus"
    );
    let mut ui = iced_test::simulator(app.view(id));
    ui.click(iced::widget::Id::new(ui::inline_edit::NAMES_ID))
        .expect("drop-down shown");
    ui.typewrite(typed);
    ui.tap_key(Key::Named(key));
    let messages: Vec<_> = ui.into_messages().collect();
    for m in messages {
        app.update(m);
    }
}

#[test]
fn inline_client_project_enter_saves_escape_rolls_back() {
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    let (id, done) = with_catalog_entry(&mut app);
    let editor = || iced::widget::Id::new(ui::inline_edit::NAMES_ID);
    // Escape: closed, nothing saved.
    inline_names(&mut app, id, "Intranet · Review", "acme", Named::Escape);
    assert!(
        iced_test::simulator(app.view(id)).find(editor()).is_err(),
        "closed"
    );
    assert!(find(&app, id, "Intranet · Review"), "old names kept");
    assert_eq!(no_commands(&mut rx), 0, "Escape saves nothing");
    // The project it already has: nothing to save.
    inline_names(&mut app, id, "Intranet · Review", "intranet", Named::Enter);
    assert_eq!(no_commands(&mut rx), 0, "unchanged");
    // Enter: the highlighted match is saved through the sync queue.
    inline_names(&mut app, id, "Intranet · Review", "acme web", Named::Enter);
    let Command::Change(Change::Edit {
        entry,
        mode: None,
        linked,
    }) = next_command(&mut rx)
    else {
        panic!("no edit")
    };
    assert_eq!(entry.id, done.id);
    assert_eq!(
        (entry.client.as_deref(), entry.project.as_deref()),
        (Some("Acme"), Some("Website")),
        "the project's client follows"
    );
    assert_eq!(entry.activity, None, "Intranet's activity cleared");
    assert_eq!(linked, []);
    assert!(
        iced_test::simulator(app.view(id)).find(editor()).is_err(),
        "closed after saving"
    );
    // A refusal opens the drop-down again, with the reason.
    app.update(Message::Core(worker::Event::Notice("Refused".into())));
    assert!(iced_test::simulator(app.view(id)).find(editor()).is_ok());
    assert!(find(&app, id, "Refused"));
}

#[test]
fn the_start_view_closes_the_inline_drop_down() {
    let (mut app, _dir) = app();
    let (id, _) = with_catalog_entry(&mut app);
    click(&mut app, id, "Intranet · Review");
    assert!(app.inline.is_some());
    app.update(Message::ShowStart(true));
    assert!(app.inline.is_none(), "closed by the Start view");
}

mod background;
mod date_picker;
mod idle;
mod local_catalog;
mod pomodoro;
mod screens;
mod touch;
mod tray;

/// The main window's top row, footer divider and status line, laid out at
/// the default window size.
fn edge_gaps(app: &App, id: window::Id) -> (f32, f32, f32) {
    let size = window_settings(WindowKind::Main).size;
    let (icon, status) = ui::status::label(&app.core_state().connectivity, |t| t.to_string());
    let mut ui =
        iced_test::Simulator::with_size(crate::ui::style::iced_settings(), size, app.view(id));
    let refresh = ui
        .find(iced::widget::Id::new(ui::REFRESH_ID))
        .unwrap()
        .bounds();
    let start = ui.find(ui::START_BUTTON).unwrap().bounds();
    let divider = ui
        .find(iced::widget::Id::new(ui::FOOTER_DIVIDER_ID))
        .unwrap()
        .bounds();
    let status = ui.find(format!("{icon} {status}")).unwrap().bounds();
    // The top row starts at its tallest item: the Start… button's frame.
    let top = refresh
        .y
        .min(start.y - iced::widget::button::DEFAULT_PADDING.top);
    (
        top,
        status.y - (divider.y + divider.height),
        size.height - (status.y + status.height),
    )
}

#[test]
fn main_window_edges_are_symmetrical() {
    let (mut app, _dir) = app();
    let _rx = with_core(&mut app);
    let id = open(&mut app);
    let edge = ui::style::STYLE.edge;
    assert!(
        edge < ui::style::STYLE.padding,
        "smaller than the side margin"
    );
    let check = |app: &App, case: &str| {
        let (top, divider, bottom) = edge_gaps(app, id);
        let close = |a: f32| (a - edge).abs() < 0.5;
        assert!(
            close(top) && close(divider) && close(bottom),
            "{case}: top {top}, divider {divider}, bottom {bottom}, edge {edge}"
        );
    };
    check(&app, "footer with the status only");
    // The catch-up link in the footer keeps the gaps.
    core_state(
        &mut app,
        AppState {
            catch_up_waiting: 2,
            provider_name: "Fake".into(),
            ..state(vec![])
        },
    );
    assert!(find(&app, id, "2 entries not in Fake"));
    check(&app, "with the catch-up link");
}

/// Shows `count` finished entries of 5 minutes yesterday from 08:00, every
/// 10 minutes, with delete on; returns the first.
fn yesterday_entries(app: &mut App, count: i64) -> tt_core::model::TimeEntry {
    let tz = jiff::tz::TimeZone::system();
    let eight = app
        .now
        .to_zoned_datetime(tz.clone())
        .date()
        .yesterday()
        .unwrap()
        .at(8, 0, 0, 0)
        .to_zoned_datetime(tz)
        .unwrap()
        .timestamp();
    let entries: Vec<_> = (0..count)
        .map(|i| {
            let mut e =
                tt_core::model::TimeEntry::started(eight + jiff::SignedDuration::from_mins(i * 10));
            e.end = Some(e.start + jiff::SignedDuration::from_mins(5));
            e.description = format!("entry {i}");
            e
        })
        .collect();
    let first = entries[0].clone();
    core_state(
        app,
        AppState {
            history: std::sync::Arc::new(entries),
            capabilities: tt_core::provider::Capabilities {
                delete: true,
                ..Default::default()
            },
            ..state(vec![])
        },
    );
    first
}

#[test]
fn main_window_sides_are_symmetrical() {
    let (mut app, _dir) = app();
    let _rx = with_core(&mut app);
    app.settings.onboarding_done = true;
    let id = open(&mut app);
    let size = window_settings(WindowKind::Main).size;
    let gap = ui::style::STYLE.side;
    let close = |a: f32, b: f32| (a - b).abs() < 0.5;
    // The default scrollbar is 10 wide, at the window's right edge.
    for (count, total, scrollbar) in [(1, "00:05:00", 0.0), (40, "03:20:00", 10.0)] {
        let first = yesterday_entries(&mut app, count);
        let mut ui =
            iced_test::Simulator::with_size(crate::ui::style::iced_settings(), size, app.view(id));
        let mut at = |s: iced::widget::Id| ui.find(s).unwrap().bounds();
        let refresh = at(iced::widget::Id::new(ui::REFRESH_ID));
        let divider = at(iced::widget::Id::new(ui::FOOTER_DIVIDER_ID));
        let row = at(ui::history::row_id("row", first.id));
        let delete = at(ui::history::row_id("delete", first.id));
        let start = ui.find(ui::START_BUTTON).unwrap().bounds();
        let day = ui.find("Yesterday").unwrap().bounds();
        let sum = ui.find(total).unwrap().bounds();
        let right = size.width - gap;
        let case = format!("{count} entries");
        assert!(
            close(refresh.x, gap) && close(divider.x, gap),
            "{case}: left"
        );
        assert!(
            close(
                start.x + start.width + iced::widget::button::DEFAULT_PADDING.right,
                right
            ) && close(divider.x + divider.width, right),
            "{case}: right {start:?} {divider:?}"
        );
        // History: the rows start with the day headers; the totals end
        // with the Delete buttons, the gap gap before the scrollbar.
        assert!(
            close(day.x, gap) && close(row.x, gap),
            "{case}: {day:?} {row:?}"
        );
        let rows_right = right - scrollbar;
        assert!(
            close(delete.x + delete.width, rows_right) && close(sum.x + sum.width, rows_right),
            "{case}: {delete:?} {sum:?}, right {rows_right}"
        );
    }
}

#[test]
fn open_drop_downs_never_cover_their_selector() {
    // iced opens a list on the larger side of its selector and squeezes a
    // taller one into the window, over the selector: the cap fits that side
    // wherever the selector is, down to the smallest window.
    let style = ui::style::STYLE;
    let selector =
        ui::style::line_height(style.text_size) + iced::widget::button::DEFAULT_PADDING.y();
    let menu = ui::style::menu_height(usize::MAX, style.text_size);
    assert!(menu >= 4.0 * selector, "a few rows: {menu}");
    for kind in [WindowKind::Main, WindowKind::Settings, WindowKind::Welcome] {
        let min = window_settings(kind).min_size.unwrap().height;
        assert!(
            menu <= (min - selector) / 2.0,
            "{kind:?}: {menu} fits beside a selector in {min}"
        );
    }
}

#[test]
fn settings_controls_share_the_label_column() {
    let (mut app, _dir) = app();
    let _rx = with_core(&mut app);
    app.settings.onboarding_done = true;
    app.settings.pomodoro.enabled = true;
    core_state(&mut app, state(vec![]));
    let id = open_kind(&mut app, WindowKind::Settings);
    let size = window_settings(WindowKind::Settings).size;
    let mut ui =
        iced_test::Simulator::with_size(crate::ui::style::iced_settings(), size, app.view(id));
    let theme = ui.find("Theme").unwrap().bounds();
    for label in [
        "Idle",
        "Screen lock",
        "Sleep",
        "Work",
        "Long break",
        "Long break interval",
        "During breaks",
        ui::settings::ACCOUNT_LABEL,
        "Client",
    ] {
        let b = ui.find(label).unwrap().bounds();
        assert!(
            (b.x - theme.x).abs() < 0.01 && (b.width - theme.width).abs() < 0.01,
            "{label} {b:?} like Theme {theme:?}"
        );
        let line = ui::style::line_height(ui::style::STYLE.text_size);
        assert!((b.height - line).abs() < 0.01, "{label} on one line: {b:?}");
    }
    // As wide as the widest label: the controls follow it closely.
    let widest = ui::style::widest(ui::style::LABELS);
    assert!(
        (theme.width - ui::style::label_width()).abs() < 0.01 && theme.width - widest <= 2.0,
        "column {} for widest label {widest}",
        theme.width
    );
}

/// Asserts that `labels` are dialog buttons in one row, in this order,
/// ending at `right` in window `id` laid out at its default size.
pub(super) fn dialog_row(app: &App, id: window::Id, labels: &[&str], right: f32) {
    let size = window_settings(app.windows.kind_of(id).unwrap()).size;
    let mut ui =
        iced_test::Simulator::with_size(crate::ui::style::iced_settings(), size, app.view(id));
    let found: Vec<_> = labels
        .iter()
        .map(|l| ui.find(*l).unwrap().bounds())
        .collect();
    ui::style::tests::assert_dialog_row(labels, &found, right);
}

/// Right edge of the content of a dialog over a window of `kind`, `inset`
/// inside its padding.
pub(super) fn dialog_right(kind: WindowKind, inset: f32) -> f32 {
    let width = window_settings(kind).size.width;
    let style = ui::style::STYLE;
    let dialog = ui::style::DIALOG_WIDTH.min(width - 2.0 * style.padding);
    f32::midpoint(width, dialog) - style.padding - inset
}

/// Right edge of a window's own content.
pub(super) fn window_right(kind: WindowKind) -> f32 {
    window_settings(kind).size.width - ui::style::STYLE.padding
}

#[test]
fn every_dialog_has_one_right_aligned_row_of_equal_buttons() {
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    let (id, done) = with_finished_entry(&mut app, tt_core::provider::Capabilities::default());
    let main = dialog_right(WindowKind::Main, 0.0);
    click(&mut app, id, ui::history::row_id("delete", done.id));
    dialog_row(&app, id, &["Cancel", "Delete"], main);
    app.update(Message::ConfirmDelete(false));

    core_state(
        &mut app,
        AppState {
            catch_up: Some(worker::CatchUpOffer {
                provider: "Fake".into(),
                plan: tt_core::sync::catchup::CatchUpPlan {
                    account: AccountId::new(),
                    new: vec![tt_core::model::EntryId::new()],
                    ..Default::default()
                },
            }),
            ..state(vec![])
        },
    );
    dialog_row(&app, id, &["Not now", "Details", "Sync"], main);

    // Settings: the add-account dialog (each step) and the remove question.
    let settings = open_kind(&mut app, WindowKind::Settings);
    add_new(&mut app, settings, Owner::Settings);
    // The dialog's scrolled content keeps clear of the scrollbar.
    let add = dialog_right(WindowKind::Settings, ui::style::STYLE.spacing);
    dialog_row(&app, settings, &["Cancel"], add);
    pick_provider(&mut app, settings, "Fake");
    dialog_row(&app, settings, &["Cancel", "Back", "Verify"], add);
    app.update(Message::Connect(
        Owner::Settings,
        connect::Msg::Field("api_key".into(), "k".into()),
    ));
    click(&mut app, settings, "Verify");
    next_command(&mut rx);
    app.update(Message::Core(CoreEvent::Verified {
        kind: ProviderKind::new("fake"),
        result: Ok(Identity::default()),
    }));
    dialog_row(&app, settings, &["Cancel", "Back", "Finish"], add);
    app.update(Message::CancelConnect);

    let account = account_view(0, None);
    let mut s = state(vec![account.clone()]);
    s.current = Some(account.account.id);
    core_state(&mut app, s);
    click(&mut app, settings, "Remove");
    dialog_row(
        &app,
        settings,
        &["Cancel", "Remove"],
        window_right(WindowKind::Settings),
    );

    let about = open_kind(&mut app, WindowKind::About);
    dialog_row(&app, about, &["Close"], window_right(WindowKind::About));
}

#[test]
fn windows_from_the_menu_never_show_the_main_window() {
    let (mut app, _dir) = app();
    let _rx = with_core(&mut app);
    app.settings.onboarding_done = true;
    for (item, kind, title) in [
        (
            "settings",
            WindowKind::Settings,
            "Settings — Stint - Time Tracker",
        ),
        ("about", WindowKind::About, ui::about::TITLE),
        (
            "month",
            WindowKind::Month,
            "This month — Stint - Time Tracker",
        ),
    ] {
        assert_eq!(
            app.update(Message::Tray(TrayEvent::Menu(item.into()))),
            [Effect::OpenWindow(kind)],
            "{item}: only its own window opens"
        );
        // Its first frame, before the window reports that it opened.
        let id = window::Id::unique();
        app.window_requested(kind, id);
        assert_eq!(app.title(id), title);
        assert!(
            !find(&app, id, ui::START_BUTTON),
            "{item}: not the main view"
        );
        app.update(Message::WindowOpened(kind, id));
        assert_eq!(app.windows.main, WindowState::Closed, "{item}");
    }
}

#[test]
fn month_window_loads_the_month_and_ticks_while_open() {
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    app.settings.onboarding_done = true;
    app.settings.experimental.this_month_goal = true;
    // A fixed day: near the start of a month it would cut the entry.
    let noon = jiff::civil::date(2030, 5, 15)
        .at(12, 0, 0, 0)
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .unwrap()
        .timestamp();
    let mut s = state(vec![]);
    s.running = Some(tt_core::model::TimeEntry::started(noon));
    s.month = Some(worker::MonthEntries {
        complete: true,
        ..Default::default()
    });
    core_state(&mut app, s);
    let id = open_kind(&mut app, WindowKind::Month);
    assert_eq!(rx.try_recv().unwrap(), Command::MonthOpened);
    assert_eq!(app.windows.main, WindowState::Closed);
    assert_eq!(app.status_tick(), Some(status::SECOND));

    let hours = |h| noon + jiff::SignedDuration::from_hours(h);
    app.update(Message::StatusTick(hours(9)));
    for text in ["May 2030", "09:00:00", "08:00:00", "00:00:00", "01:00:00"] {
        assert!(find(&app, id, text), "{text}");
    }
    app.update(Message::StatusTick(
        hours(9) + jiff::SignedDuration::from_secs(1),
    ));
    assert!(find(&app, id, "09:00:01"), "grows with each tick");

    app.update(Message::CloseRequested(id));
    assert_eq!(app.windows.month, WindowState::Closed);
    assert_eq!(rx.try_recv().unwrap(), Command::MonthClosed);
    assert_eq!(app.status_tick(), None);
}

#[test]
fn experimental_goal_shows_and_saves_its_working_day() {
    use tt_core::month::WorkDay;
    let (mut app, _dir) = app();
    let mut rx = with_core(&mut app);
    app.settings.onboarding_done = true;
    core_state(&mut app, state(vec![]));
    let settings = open_kind(&mut app, WindowKind::Settings);
    let month = open_kind(&mut app, WindowKind::Month);
    assert!(find(&app, month, ui::month::TOTAL));
    assert!(
        !find(&app, settings, ui::settings::WORK_DAY) && !find(&app, month, ui::month::GOAL),
        "hidden until switched on in the file"
    );
    app.settings.experimental.this_month_goal = true;
    assert!(find(&app, settings, ui::settings::WORK_DAY));
    assert!(find(&app, month, "Full working days (8h)"));
    assert_eq!(rx.try_recv().unwrap(), Command::MonthOpened);
    app.update(Message::WorkDayChanged(WorkDay(360)));
    let Command::SaveSettings(saved) = next_command(&mut rx) else {
        panic!("settings are saved")
    };
    assert_eq!(saved.experimental.goal(), Some(WorkDay(360)));
    assert!(find(&app, month, "Full working days (6h)"));
}

#[test]
fn settings_edges_and_away_rows() {
    let (mut app, _dir) = app();
    let _rx = with_core(&mut app);
    app.settings.onboarding_done = true;
    core_state(&mut app, state(vec![]));
    let id = open_kind(&mut app, WindowKind::Settings);
    let size = window_settings(WindowKind::Settings).size;
    let mut ui =
        iced_test::Simulator::with_size(crate::ui::style::iced_settings(), size, app.view(id));
    let mut at = |label: &str| ui.find(label).unwrap().bounds();
    let edge = ui::style::STYLE.edge;

    let general = at("General");
    assert!((general.y - edge).abs() < 0.5, "top gap: {general:?}");
    let content = ui
        .find(iced::widget::Id::new(ui::settings::SETTINGS_CONTENT_ID))
        .unwrap()
        .bounds();
    // The last row (no local clients) ends with the client's Manage.
    let manage = ui
        .find(iced::widget::Id::new(ui::local_catalog::MANAGE_ID))
        .unwrap()
        .bounds();
    let last = manage.y + manage.height;
    let bottom = content.y + content.height - last;
    assert!((bottom - edge).abs() < 0.5, "bottom gap {bottom}");

    // Idle, then Screen lock, then Sleep; the idle time on Idle's line.
    let mut at = |label: &str| ui.find(label).unwrap().bounds();
    let (idle, lock, sleep, after) = (
        at("Idle"),
        at("Screen lock"),
        at("Sleep"),
        at(ui::settings::AFTER),
    );
    assert!(
        idle.y < lock.y && lock.y < sleep.y,
        "{idle:?} {lock:?} {sleep:?}"
    );
    assert!(
        (after.center_y() - idle.center_y()).abs() < 1.0 && after.x > idle.x,
        "idle time on the Idle line: {after:?}"
    );
    assert!(ui.find("Idle after").is_err() && ui.find("No input").is_err());
}
