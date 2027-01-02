//! Mobile: screens in one window, and Back.

use super::*;
use crate::ui::{inline_edit, local_catalog, running_entry, start_form};

/// An app with its main window open and a core.
pub(super) struct Phone {
    pub(super) app: App,
    pub(super) id: window::Id,
    pub(super) rx: tokio::sync::mpsc::UnboundedReceiver<Command>,
    _dir: tempfile::TempDir,
}

pub(super) fn phone_deps(dir: &tempfile::TempDir, os: Os) -> Deps {
    ui::testing::use_style(os);
    let mut deps = Deps {
        os,
        tray: None,
        ..deps(dir)
    };
    deps.settings.onboarding_done = true;
    deps
}

pub(super) fn phone_with(os: Os, onboarding_done: bool) -> Phone {
    let dir = tempfile::tempdir().unwrap();
    let mut deps = phone_deps(&dir, os);
    deps.settings.onboarding_done = onboarding_done;
    let mut app = App::new(deps);
    let rx = with_core(&mut app);
    let id = open(&mut app);
    Phone {
        app,
        id,
        rx,
        _dir: dir,
    }
}

fn phone() -> Phone {
    phone_with(Os::Android, true)
}

pub(super) fn catalog_state() -> AppState {
    AppState {
        catalog: super::local_catalog::catalog().into(),
        ..state(vec![])
    }
}

/// The messages of a key press in the window.
fn key(app: &App, id: window::Id, key: Named) -> Vec<Message> {
    let mut ui = iced_test::simulator(app.view(id));
    ui.tap_key(Key::Named(key));
    ui.into_messages().collect()
}

/// Presses Android's Back. `None`: the app has no use for it, so it leaves
/// the app.
fn press_back(p: &mut Phone) -> Option<Vec<Effect>> {
    let mut messages = key(&p.app, p.id, Named::BrowserBack);
    assert!(messages.len() <= 1, "{messages:?}");
    messages.pop().map(|m| p.app.update(m))
}

#[test]
fn settings_and_about_are_screens() {
    for os in [Os::Ios, Os::Android] {
        let mut p = phone_with(os, true);
        assert_eq!(
            click(&mut p.app, p.id, iced::widget::Id::new(ui::SETTINGS_ID)),
            [],
            "no window"
        );
        assert_eq!(p.app.screens, [WindowKind::Settings]);
        assert!(find(&p.app, p.id, "General") && find(&p.app, p.id, "Settings"));
        assert_eq!(p.app.window(), WindowState::Open(p.id), "main stays open");

        // From a screen: back returns to it, not to the main screen.
        assert_eq!(p.app.update(Message::OpenAbout), []);
        assert!(find(&p.app, p.id, "About"));
        assert!(!find(&p.app, p.id, "Close"), "the header has the button");
        assert_eq!(p.app.update(Message::CloseKind(WindowKind::About)), []);
        assert_eq!(p.app.screens, [WindowKind::Settings]);
        click(&mut p.app, p.id, iced::widget::Id::new(ui::BACK_ID));
        assert_eq!(p.app.screens, []);
        assert!(!find(&p.app, p.id, "General"));
    }
}

#[test]
fn month_is_a_screen_that_loads_the_month_while_open() {
    let mut p = phone();
    while p.rx.try_recv().is_ok() {}
    assert_eq!(click(&mut p.app, p.id, ui::month::NAME), [], "no window");
    assert_eq!(p.app.screens, [WindowKind::Month]);
    assert_eq!(p.rx.try_recv().unwrap(), Command::MonthOpened);
    assert!(find(&p.app, p.id, ui::month::TOTAL));
    assert_eq!(press_back(&mut p), Some(vec![]));
    assert_eq!(p.app.screens, []);
    assert_eq!(p.rx.try_recv().unwrap(), Command::MonthClosed);
}

#[test]
fn a_screen_takes_the_presses_of_the_main_screen() {
    let mut p = phone();
    let start = iced_test::simulator(p.app.view(p.id))
        .find(ui::START_BUTTON)
        .unwrap()
        .bounds()
        .center();
    p.app.update(Message::OpenAbout);
    let mut ui = iced_test::simulator(p.app.view(p.id));
    ui.point_at(start);
    ui.simulate(iced_test::simulator::click());
    assert_eq!(ui.into_messages().count(), 0);
}

#[test]
fn desktop_windows_have_no_header() {
    let (mut app, _dir) = app();
    let _rx = with_core(&mut app);
    for kind in [
        WindowKind::Main,
        WindowKind::Settings,
        WindowKind::Welcome,
        WindowKind::About,
        WindowKind::Month,
    ] {
        let id = open_kind(&mut app, kind);
        assert!(!find_id(&app, id, ui::BACK_ID), "{kind:?}");
        assert_eq!(key(&app, id, Named::BrowserBack).len(), 0, "{kind:?}");
    }
}

#[test]
fn leaving_welcome_finishes_onboarding() {
    let mut p = phone_with(Os::Android, false);
    assert_eq!(core_state(&mut p.app, state(vec![])), []);
    assert_eq!(p.app.screens, [WindowKind::Welcome]);
    assert!(find(&p.app, p.id, "Welcome to Stint"));
    // From the connect steps, Back returns to the choice first.
    let fake = ProviderKind::new("fake");
    p.app
        .update(Message::Connect(Owner::Welcome, connect::Msg::Choose(fake)));
    assert_eq!(press_back(&mut p), Some(vec![]));
    assert_eq!(p.app.welcome_flow.step, connect::Step::Choose);
    assert!(!p.app.settings().onboarding_done);
    assert_eq!(press_back(&mut p), Some(vec![]));
    assert_eq!(p.app.screens, []);
    assert!(p.app.settings().onboarding_done);
    assert_eq!(core_state(&mut p.app, state(vec![])), [], "asked once");
}

#[test]
fn choosing_in_welcome_returns_to_the_main_screen() {
    let mut p = phone_with(Os::Ios, false);
    core_state(&mut p.app, state(vec![]));
    choose(
        &mut p.app,
        p.id,
        Owner::Welcome,
        ui::settings::AccountChoice::Local,
    );
    assert_eq!(p.app.screens, []);
    assert!(p.app.settings().onboarding_done);
}

#[test]
fn main_screen_commands_leave_the_screens() {
    let mut p = phone();
    p.app.update(Message::OpenSettings);
    p.app.update(Message::AddAccount);
    p.app.update(Message::OpenAbout);
    p.app.update(Message::SyncEntries);
    assert_eq!(p.app.screens, []);
    assert!(p.app.settings_flow.is_none(), "Settings cleaned up");
}

/// Opens every kind of layer, then closes them with Back, one at a time.
#[test]
fn back_closes_the_topmost_layer() {
    type Case = (&'static str, Vec<Message>, fn(&App) -> bool);
    let mut p = phone();
    let running = running_since(jiff::Timestamp::now(), "Website");
    let entry = running.running.as_ref().unwrap().id;
    core_state(
        &mut p.app,
        AppState {
            running: running.running,
            ..catalog_state()
        },
    );
    let cases: [Case; 9] = [
        (
            "delete question",
            vec![Message::History(ui::history::Msg::Delete(entry))],
            |a| a.confirm_delete.is_some(),
        ),
        (
            "editor",
            vec![Message::Inline(inline_edit::Msg::Open(
                entry,
                inline_edit::Target::Description,
            ))],
            |a| a.inline.is_some(),
        ),
        ("Start view", vec![Message::ShowStart(true)], |a| {
            a.start_open
        }),
        (
            "Stop at…",
            vec![Message::Running(running_entry::Msg::StopAt(true))],
            |a| a.running_view.stop_at.is_some(),
        ),
        (
            "add account",
            vec![Message::OpenSettings, Message::AddAccount],
            |a| a.settings_flow.is_some(),
        ),
        (
            "remove question",
            vec![Message::AskRemove(Some(AccountId::new()))],
            |a| a.confirm_remove.is_some(),
        ),
        (
            "project editor",
            vec![Message::LocalCatalog(local_catalog::Msg::EditProject(
                "website".into(),
            ))],
            |a| a.local_catalog.open_editor().is_some(),
        ),
        (
            "client dialog",
            vec![Message::LocalCatalog(local_catalog::Msg::Manage)],
            |a| a.local_catalog.close_topmost().is_some(),
        ),
        (
            "project question",
            vec![Message::LocalCatalog(local_catalog::Msg::DeleteProject(
                "website".into(),
            ))],
            |a| a.local_catalog.close_topmost().is_some(),
        ),
    ];
    for (name, open, is_open) in cases {
        for message in open {
            p.app.update(message);
        }
        assert!(is_open(&p.app), "{name} open");
        let screens = p.app.screens.clone();
        assert!(press_back(&mut p).is_some());
        assert!(!is_open(&p.app), "{name} closed");
        assert_eq!(p.app.screens, screens, "{name}: the screen stays");
    }
    assert!(press_back(&mut p).is_some());
    assert_eq!(p.app.screens, [], "then the screen");
    assert_eq!(press_back(&mut p), None, "then the app");
    assert!(p.app.core_state().running.is_some(), "still running");
    assert!(
        commands(&mut p.rx)
            .iter()
            .all(|c| !matches!(c, Command::Stop { .. } | Command::Change(_)))
    );
}

#[test]
fn back_closes_nested_layers_one_by_one() {
    let mut p = phone();
    core_state(&mut p.app, catalog_state());
    // The Start view's open value, then the view.
    p.app.update(Message::ShowStart(true));
    let project = start_form::Msg::Open(start_form::Field::Project);
    p.app.update(Message::StartForm(project));
    assert!(find_id(&p.app, p.id, inline_edit::NAMES_ID));
    assert!(press_back(&mut p).is_some());
    assert!(!find_id(&p.app, p.id, inline_edit::NAMES_ID));
    assert!(p.app.start_open);
    assert!(press_back(&mut p).is_some());
    assert!(!p.app.start_open);

    // The client's delete question, then its dialog.
    p.app.update(Message::OpenSettings);
    for msg in [local_catalog::Msg::Manage, local_catalog::Msg::DeleteClient] {
        p.app.update(Message::LocalCatalog(msg));
    }
    assert!(press_back(&mut p).is_some());
    assert!(p.app.local_catalog.close_topmost().is_some(), "the dialog");
    assert!(press_back(&mut p).is_some());
    assert!(p.app.local_catalog.close_topmost().is_none());
    assert_eq!(p.app.screens, [WindowKind::Settings]);
}

#[test]
fn an_open_drop_down_takes_back() {
    let mut p = phone();
    p.app.update(Message::OpenSettings);
    let mut ui = iced_test::simulator(p.app.view(p.id));
    let theme = p.app.settings().theme.to_string();
    ui.click(theme.as_str()).unwrap();
    ui.tap_key(Key::Named(Named::BrowserBack));
    ui.tap_key(Key::Named(Named::BrowserBack));
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(
        matches!(messages[..], [Message::CloseKind(WindowKind::Settings)]),
        "only the second: {messages:?}"
    );
}

#[test]
fn main_screen_offers_settings_with_about_in_it_but_no_quit() {
    let mut p = phone();
    for label in ["Settings", "About", "Quit"] {
        assert!(!find(&p.app, p.id, label), "no {label}");
    }
    let settings = iced::widget::Id::new(ui::SETTINGS_ID);
    click(&mut p.app, p.id, settings);
    let mut ui = iced_test::Simulator::with_size(
        iced::Settings::default(),
        iced::Size::new(390.0, 2400.0),
        p.app.view(p.id),
    );
    ui.click(ui::about::TITLE).unwrap();
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(matches!(messages[..], [Message::OpenAbout]), "{messages:?}");
}

#[test]
fn mobile_settings_hide_what_only_desktops_have() {
    let shown = |app: &App, id, labels: &[&str]| -> Vec<bool> {
        labels.iter().map(|l| find(app, id, l)).collect()
    };
    let both = ["General", "Theme", "Pomodoro", "Accounts", "Local catalog"];
    let desktop = [
        "Start at login",
        "Away from the computer",
        "Screen lock",
        "Sleep",
    ];

    let mut p = phone();
    core_state(&mut p.app, catalog_state());
    p.app.update(Message::OpenSettings);
    assert_eq!(shown(&p.app, p.id, &both), [true; 5]);
    assert_eq!(shown(&p.app, p.id, &desktop), [false; 4]);
    assert!(find(&p.app, p.id, ui::settings::USE_BREAKS));

    let (mut app, _dir) = app();
    let _rx = with_core(&mut app);
    core_state(&mut app, catalog_state());
    let id = open_kind(&mut app, WindowKind::Settings);
    assert_eq!(shown(&app, id, &both), [true; 5]);
    assert_eq!(shown(&app, id, &desktop), [true; 4]);
}

/// iced keeps the last forced mode when `theme` returns `None` again.
#[test]
fn the_system_theme_returns_after_a_forced_one() {
    let mut p = phone();
    p.app.update(Message::OsThemeDetected(Theme::Light));
    p.app.update(Message::ThemeChanged(ThemePreference::Dark));
    assert_eq!(p.app.theme(), Some(Theme::Dark));
    p.app.update(Message::ThemeChanged(ThemePreference::System));
    assert_eq!(p.app.theme(), Some(Theme::Light));
    // The phone switches while the app is open.
    p.app
        .update(Message::OsThemeDetected(crate::theme::from_mode(
            iced::theme::Mode::Dark,
        )));
    assert_eq!(p.app.theme(), Some(Theme::Dark));
}

#[test]
fn returning_to_the_app_rereads_the_clock_format() {
    for os in [Os::Ios, Os::Android] {
        let mut p = phone_with(os, true);
        yesterday_entries(&mut p.app, 1);
        assert!(find(&p.app, p.id, "08:00"));
        let effects = p.app.update(Message::WindowFocused(window::Id::unique()));
        assert_eq!(
            effects[..2],
            [Effect::DetectTheme, Effect::DetectTimeFormat]
        );
        let h12 = ui::TimeFormat { h24: false };
        p.app.update(Message::TimeFormatDetected(h12));
        assert_eq!(p.app.options.time_format, h12);
        assert!(find(&p.app, p.id, "8:00 AM"));
    }
}

#[test]
fn the_main_screen_keeps_its_scroll_position() {
    let mut main = phone();
    yesterday_entries(&mut main.app, 60);
    // The same app with Settings open.
    let mut settings = phone();
    core_state(&mut settings.app, main.app.core_state.clone());
    settings.app.update(Message::OpenSettings);

    // Near the top, where the history reports its position.
    let scroll = |ui: &mut iced_test::Simulator<'_, Message>| -> Vec<f32> {
        ui.point_at(iced::Point::new(500.0, 400.0));
        ui.scroll(iced::mouse::ScrollDelta::Pixels { x: 0.0, y: -20.0 });
        ui.drain()
            .filter_map(|m| match m {
                Message::History(ui::history::Msg::Scrolled { offset, .. }) => Some(offset),
                _ => None,
            })
            .collect()
    };
    let mut ui = iced_test::simulator(main.app.view(main.id));
    assert_eq!(scroll(&mut ui), [20.0]);
    let mut ui = ui
        .rebuild(settings.app.view(settings.id))
        .rebuild(main.app.view(main.id));
    assert_eq!(scroll(&mut ui), [40.0], "on from where it was");
}
