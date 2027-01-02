//! Tray and menu bar lifecycle.

use std::sync::{Arc, Mutex};

use tt_core::timer::{RecentProject, StartRequest};
use tt_platform::tray::ItemKind;

use super::*;

/// An app whose tray factory records menus, or fails with `tray`'s error.
pub(super) fn tray_app(os: Os, tray: Result<(), Unavailable>, settings: Settings) -> Setup {
    tray_app_with(Recorder::default(), os, tray, settings)
}

fn tray_app_with(
    recorder: Recorder,
    os: Os,
    tray: Result<(), Unavailable>,
    settings: Settings,
) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let menus = recorder.menus.clone();
    let changes = recorder.changes.clone();
    let deps = Deps {
        settings,
        os,
        tray: Some(Box::new(move || {
            tray.map(|()| Box::new(recorder) as Box<dyn Tray>)
        })),
        ..deps(&dir)
    };
    let (app, boot) = App::boot(deps);
    Setup {
        app,
        boot,
        menus,
        changes,
        _dir: dir,
    }
}

pub(super) struct Setup {
    pub(super) app: App,
    boot: Vec<Effect>,
    menus: Arc<Mutex<Vec<TrayMenu>>>,
    changes: Arc<Mutex<Vec<StatusChange>>>,
    _dir: tempfile::TempDir,
}

/// Linux, tray created.
pub(super) fn linux() -> Setup {
    let mut s = tray_app(Os::Linux, Ok(()), Settings::default());
    s.app.update(Message::CreateTray);
    s
}

pub(super) fn last_menu(s: &Setup) -> TrayMenu {
    s.menus
        .lock()
        .unwrap()
        .last()
        .cloned()
        .expect("a menu was set")
}

pub(super) fn pick(app: &mut App, id: &str) -> Vec<Effect> {
    app.update(Message::Tray(TrayEvent::Menu(id.into())))
}

fn recent(project: &str) -> RecentProject {
    RecentProject {
        client: Some("Acme".into()),
        project: Some(project.into()),
        activity: None,
    }
}

fn hidden_dock() -> Effect {
    Effect::SetDockIcon {
        visible: false,
        activate: false,
    }
}

fn shown_dock(activate: bool) -> Effect {
    Effect::SetDockIcon {
        visible: true,
        activate,
    }
}

#[test]
fn tray_is_created_by_the_first_message_after_boot() {
    let dir = tempfile::tempdir().unwrap();
    let created = Arc::new(Mutex::new(0));
    let count = created.clone();
    let (mut app, effects) = App::boot(Deps {
        tray: Some(Box::new(move || {
            *count.lock().unwrap() += 1;
            Ok(Box::new(Recorder::default()))
        })),
        ..deps(&dir)
    });
    assert_eq!(effects[0], Effect::CreateTray);
    assert_eq!(*created.lock().unwrap(), 0, "not created in boot");
    assert!(matches!(app.tray, TrayState::Pending(_)));

    app.update(Message::CreateTray);
    app.update(Message::CreateTray);
    assert_eq!(*created.lock().unwrap(), 1, "created once");
    assert!(matches!(app.tray, TrayState::Present(_)));
}

#[test]
fn menu_follows_state_and_skips_identical_updates() {
    let mut s = linux();
    assert_eq!(last_menu(&s).items[1].label, "Not tracking");
    let count = s.menus.lock().unwrap().len();

    let running = running_since(jiff::Timestamp::now(), "Website");
    core_state(&mut s.app, running.clone());
    let menu = last_menu(&s);
    assert!(menu.items[1].label.starts_with("Website — since "));
    let stop = menu.items.iter().find(|i| i.label == "Stop").unwrap();
    assert!(stop.enabled, "Stop enabled");
    core_state(&mut s.app, running);
    assert_eq!(s.menus.lock().unwrap().len(), count + 1, "no repeat");
}

#[test]
fn menu_actions_send_commands_and_open_windows() {
    let mut s = linux();
    let mut rx = with_core(&mut s.app);
    core_state(
        &mut s.app,
        AppState {
            recent: worker::Recent {
                combinations: vec![recent("Website"), recent("Shop")],
                ..Default::default()
            },
            ..AppState::default()
        },
    );

    assert_eq!(pick(&mut s.app, "stop"), []);
    assert_eq!(next_command(&mut rx), Command::Stop { end: None });

    assert_eq!(
        pick(&mut s.app, &crate::tray::recent_id(&recent("Shop"))),
        []
    );
    assert_eq!(
        next_command(&mut rx),
        Command::Start {
            request: StartRequest {
                client: Some("Acme".into()),
                project: Some("Shop".into()),
                ..StartRequest::default()
            },
            mode: None,
        }
    );
    assert_eq!(
        pick(&mut s.app, &crate::tray::recent_id(&recent("Gone"))),
        [],
        "no longer recent"
    );
    assert_eq!(pick(&mut s.app, "summary"), []);
    assert!(rx.try_recv().is_err());

    // Linux opens the main window at launch; it is still opening.
    assert_eq!(pick(&mut s.app, "start-form"), []);
    let id = open_kind(&mut s.app, WindowKind::Main);
    s.app.start_open = false;
    assert_eq!(
        pick(&mut s.app, "start-form"),
        [
            Effect::FocusWindow(id),
            Effect::Focus(crate::ui::start_form::DESCRIPTION_ID)
        ]
    );
    assert!(s.app.start_open, "Start… opens the Start view");
    // About opens its own window; the main window and its Start view stay.
    assert_eq!(
        pick(&mut s.app, "about"),
        [Effect::OpenWindow(WindowKind::About)]
    );
    assert!(s.app.start_open);
    let about = open_kind(&mut s.app, WindowKind::About);
    assert_eq!(pick(&mut s.app, "about"), [Effect::FocusWindow(about)]);
    assert_eq!(
        s.app.update(Message::CloseKind(WindowKind::About)),
        [Effect::CloseWindow(about)],
        "Close closes only the About window"
    );
    assert_eq!(s.app.windows.main, crate::app::WindowState::Open(id));
    assert_eq!(pick(&mut s.app, "open"), [Effect::FocusWindow(id)]);
    assert_eq!(
        s.app.update(Message::Tray(TrayEvent::Activate)),
        [Effect::FocusWindow(id)]
    );
    assert_eq!(
        pick(&mut s.app, "settings"),
        [Effect::OpenWindow(WindowKind::Settings)]
    );

    let effects = pick(&mut s.app, "quit");
    assert!(effects.contains(&Effect::CloseWindow(id)));
    assert!(effects.contains(&Effect::StartQuitTimer));
    assert_eq!(next_command(&mut rx), Command::Quit);
}

#[test]
fn quitting_removes_the_tray() {
    let mut s = linux();
    s.app.update(Message::Quit);
    s.app.update(Message::QuitTimedOut);
    assert!(matches!(s.app.tray, TrayState::None));
}

#[test]
fn close_with_tray_keeps_running() {
    let mut s = linux();
    s.app.update(Message::Activate);
    let id = open_kind(&mut s.app, WindowKind::Main);
    assert_eq!(
        s.app.update(Message::CloseRequested(id)),
        [Effect::CloseWindow(id)]
    );
    assert_eq!(s.app.lifecycle, Lifecycle::Running);
}

#[test]
fn without_tray_the_window_opens_and_closing_it_quits() {
    let no_host = || Err(Unavailable::NoHost("no watcher".into()));
    // Every way the main window closes quits; other windows just close.
    for close in [Message::CloseRequested, Message::WindowClosed] {
        let mut s = tray_app(Os::Linux, no_host(), Settings::default());
        assert_eq!(s.app.update(Message::CreateTray), [], "opening since boot");
        let id = open_kind(&mut s.app, WindowKind::Main);
        s.app.update(Message::OpenSettings);
        let settings = open_kind(&mut s.app, WindowKind::Settings);
        assert_eq!(
            s.app.update(Message::CloseRequested(settings)),
            [Effect::CloseWindow(settings)]
        );
        let effects = s.app.update(close(id));
        assert!(effects.contains(&Effect::StartQuitTimer), "{effects:?}");
        assert_eq!(s.app.lifecycle, Lifecycle::Quitting);
    }
    let mut s = tray_app(Os::Linux, no_host(), Settings::default());
    s.app.update(Message::CreateTray);
    let id = open_kind(&mut s.app, WindowKind::Main);
    // The footprint tool's close-window request only closes.
    assert_eq!(
        s.app.update(Message::CloseKind(WindowKind::Main)),
        [Effect::CloseWindow(id)]
    );
    assert_eq!(s.app.lifecycle, Lifecycle::Running);

    // macOS menu-bar-only opens no window at launch; without a tray it must.
    let mut s = tray_app(Os::MacOs, no_host(), Settings::default());
    assert_eq!(s.boot, [Effect::CreateTray, PROBE]);
    assert_eq!(
        s.app.update(Message::CreateTray),
        [shown_dock(true), Effect::OpenWindow(WindowKind::Main)]
    );
}

#[test]
fn settings_explain_a_missing_tray() {
    let failed =
        "The tray icon could not be shown (no D-Bus), so Stint quits when its window is closed.";
    for (tray, hint) in [
        (Ok(()), None),
        (
            Err(Unavailable::NoHost("no watcher".into())),
            Some(crate::tray::NO_TRAY_HINT),
        ),
        (Err(Unavailable::Failed("no D-Bus".into())), Some(failed)),
    ] {
        let mut s = tray_app(Os::Linux, tray, Settings::default());
        s.app.update(Message::CreateTray);
        s.app.update(Message::OpenSettings);
        let id = open_kind(&mut s.app, WindowKind::Settings);
        for text in [crate::tray::NO_TRAY_HINT, failed] {
            assert_eq!(find(&s.app, id, text), hint == Some(text), "{text}");
        }
        assert!(!find(&s.app, id, MENU_BAR_ONLY), "macOS only");
    }
}

const MENU_BAR_ONLY: &str = "Menu bar only (no Dock icon while windows are closed)";

#[test]
fn macos_menu_bar_only_launch_has_no_window_and_no_dock_icon() {
    let mut s = tray_app(Os::MacOs, Ok(()), Settings::default());
    assert_eq!(s.boot, [Effect::CreateTray, PROBE]);
    assert_eq!(s.app.update(Message::CreateTray), [hidden_dock()]);

    // Opening a window shows the Dock icon first; closing the last hides it.
    assert_eq!(
        pick(&mut s.app, "open"),
        [shown_dock(true), Effect::OpenWindow(WindowKind::Main)]
    );
    let id = open_kind(&mut s.app, WindowKind::Main);
    assert_eq!(
        s.app.update(Message::OpenSettings),
        [Effect::OpenWindow(WindowKind::Settings)]
    );
    let settings = open_kind(&mut s.app, WindowKind::Settings);
    assert_eq!(
        s.app.update(Message::CloseRequested(id)),
        [Effect::CloseWindow(id)]
    );
    assert_eq!(
        s.app.update(Message::CloseRequested(settings)),
        [hidden_dock(), Effect::CloseWindow(settings)]
    );
}

#[test]
fn macos_menu_bar_only_off_keeps_the_dock_icon() {
    let mut s = tray_app(Os::MacOs, Ok(()), Settings::default());
    s.app.update(Message::CreateTray);
    let _rx = with_core(&mut s.app);
    s.app.update(Message::OpenSettings);
    let id = open_kind(&mut s.app, WindowKind::Settings);
    assert_eq!(click(&mut s.app, id, MENU_BAR_ONLY), [], "already shown");
    assert!(!s.app.settings().menu_bar_only);
    assert_eq!(
        s.app.update(Message::CloseRequested(id)),
        [Effect::CloseWindow(id)],
        "Dock icon stays"
    );

    // Off at launch: the window opens; the Dock icon follows on the first message.
    let mut s = tray_app(
        Os::MacOs,
        Ok(()),
        Settings {
            menu_bar_only: false,
            ..Settings::default()
        },
    );
    assert_eq!(
        s.boot,
        [
            Effect::CreateTray,
            PROBE,
            Effect::OpenWindow(WindowKind::Main)
        ]
    );
    assert_eq!(s.app.update(Message::CreateTray), [shown_dock(true)]);
}

#[test]
fn background_launch_never_activates_for_the_dock_icon() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = App::boot(Deps {
        os: Os::MacOs,
        options: Options {
            background: true,
            ..Options::default()
        },
        ..deps(&dir)
    });
    app.update(Message::CreateTray);
    assert_eq!(
        app.update(Message::Activate),
        [shown_dock(false), Effect::OpenWindow(WindowKind::Main)]
    );
}

/// A menu bar click does not make the app active, and with the Dock icon
/// already shown nothing else does.
#[test]
fn windows_opened_from_the_menu_bar_take_focus() {
    let dir = tempfile::tempdir().unwrap();
    for (os, background, kind, focused) in [
        (Os::MacOs, false, WindowKind::About, true),
        (Os::MacOs, false, WindowKind::Idle, false),
        (Os::MacOs, true, WindowKind::About, false),
        (Os::Linux, false, WindowKind::About, false),
    ] {
        let (mut app, _) = App::boot(Deps {
            os,
            options: Options {
                background,
                ..Options::default()
            },
            ..deps(&dir)
        });
        app.update(Message::WindowOpened(
            WindowKind::Main,
            window::Id::unique(),
        ));
        app.show(kind);
        let id = window::Id::unique();
        let effects = app.update(Message::WindowOpened(kind, id));
        assert_eq!(
            effects.contains(&Effect::FocusWindow(id)),
            focused,
            "{os:?} {background} {kind:?}"
        );
    }
}

/// Feeds core events into the app until `done` holds.
async fn pump(
    app: &mut App,
    events: &mut (impl futures::Stream<Item = CoreEvent> + Unpin),
    done: impl Fn(&App) -> bool,
) {
    while !done(app) {
        let event = tokio::time::timeout(std::time::Duration::from_secs(5), events.next())
            .await
            .expect("core answers")
            .expect("core runs");
        app.update(Message::Core(event));
    }
}

fn running_project(app: &App) -> Option<&str> {
    app.core_state().running.as_ref()?.project.as_deref()
}

/// Start recent and Stop from the tray against the real core worker with an
/// in-memory store (local-only).
#[tokio::test]
async fn tray_starts_recent_projects_and_stops_through_core() {
    let mut s = linux();
    let mut events = Box::pin(worker::run(s.app.core_config.clone()));
    let ready = events.next().await.unwrap();
    let CoreEvent::Ready(tx) = &ready else {
        panic!("first event must be Ready");
    };
    let tx = tx.clone();
    s.app.update(Message::Core(ready));
    let start = |client: Option<&str>, project: &str| Command::Start {
        request: StartRequest {
            client: client.map(Into::into),
            project: Some(project.into()),
            ..StartRequest::default()
        },
        mode: None,
    };

    // An earlier entry makes "Acme / Website" a recent project.
    tx.send(start(Some("Acme"), "Website")).unwrap();
    pump(&mut s.app, &mut events, |a| running_project(a).is_some()).await;
    pick(&mut s.app, "stop");
    pump(&mut s.app, &mut events, |a| running_project(a).is_none()).await;
    let menu = last_menu(&s);
    assert_eq!(menu.items[1].label, "Not tracking");
    let ItemKind::Submenu(items) = &menu.items[4].kind else {
        panic!("Start is a submenu")
    };
    assert_eq!(items[0].label, "Acme / Website");

    pick(&mut s.app, &items[0].id);
    pump(&mut s.app, &mut events, |a| running_project(a).is_some()).await;
    let running = s.app.core_state().running.clone().unwrap();
    assert_eq!(running.client.as_deref(), Some("Acme"));
    assert_eq!(running.project.as_deref(), Some("Website"));
    assert_eq!(running.description, "");
    assert!(last_menu(&s).items[1].label.starts_with("Website — since "));

    // Switch: picking another recent project stops the running entry first.
    tx.send(start(None, "Docs")).unwrap();
    pump(&mut s.app, &mut events, |a| {
        running_project(a) == Some("Docs")
    })
    .await;
    pick(&mut s.app, &crate::tray::recent_id(&recent("Website")));
    pump(&mut s.app, &mut events, |a| {
        running_project(a) == Some("Website")
    })
    .await;
    assert!(s.app.core_state().last_end.is_some(), "Docs entry ended");
}

// ---- status (icon, title, tooltip, ticker) ----

/// macOS app whose recording tray draws titles, tray created.
fn titled() -> Setup {
    let recorder = Recorder {
        shows_title: true,
        ..Recorder::default()
    };
    let mut s = tray_app_with(recorder, Os::MacOs, Ok(()), Settings::default());
    s.app.update(Message::CreateTray);
    s
}

pub(super) fn shown(app: &App) -> &Status {
    app.tray_status.as_ref().expect("a status was set")
}

#[test]
fn status_follows_state_and_sends_only_changes() {
    let mut s = titled();
    assert_eq!(shown(&s.app).tooltip, "Not tracking");
    assert_eq!(shown(&s.app).title, None);
    let idle_icon = shown(&s.app).icon;
    assert_eq!(s.changes.lock().unwrap().len(), 1);

    let start = jiff::Timestamp::now() - jiff::SignedDuration::from_secs(65);
    core_state(&mut s.app, running_since(start, "Website"));
    assert!(shown(&s.app).tooltip.starts_with("Website — 00:01"));
    assert_ne!(shown(&s.app).icon, idle_icon, "running icon");

    // Ticks re-derive the title from the entry start and send only it.
    let at = start + jiff::SignedDuration::from_secs(3909);
    s.app.update(Message::StatusTick(at));
    assert_eq!(shown(&s.app).title.as_deref(), Some("01:05:09"));
    let count = s.changes.lock().unwrap().len();
    s.app
        .update(Message::StatusTick(at + jiff::SignedDuration::from_secs(1)));
    assert_eq!(
        s.changes.lock().unwrap().last(),
        Some(&StatusChange {
            title: Some(Some("01:05:10".into())),
            ..StatusChange::default()
        })
    );
    s.app
        .update(Message::StatusTick(at + jiff::SignedDuration::from_secs(1)));
    assert_eq!(
        s.changes.lock().unwrap().len(),
        count + 1,
        "identical: no call"
    );

    core_state(&mut s.app, AppState::default());
    assert_eq!(shown(&s.app).title, None);
    assert_eq!(shown(&s.app).tooltip, "Not tracking");
    assert_eq!(shown(&s.app).icon, idle_icon);
}

#[test]
fn one_ticker_runs_only_while_tracking() {
    let mut s = titled();
    assert_eq!(s.app.status_tick(), None, "not tracking: no timer");
    core_state(&mut s.app, running_since(jiff::Timestamp::now(), "Website"));
    assert_eq!(s.app.status_tick(), Some(status::SECOND));
    s.app
        .update(Message::StatusSetting(StatusSetting::ShowSeconds, false));
    assert_eq!(s.app.status_tick(), Some(status::MINUTE));
    // An open window needs seconds for its elapsed time.
    s.app.update(Message::Activate);
    open_kind(&mut s.app, WindowKind::Main);
    assert_eq!(s.app.status_tick(), Some(status::SECOND));

    // Without a visible title (Windows): minute ticks for the tooltip.
    let mut s = linux();
    s.app.windows.main = WindowState::Closed;
    core_state(&mut s.app, running_since(jiff::Timestamp::now(), "Website"));
    assert_eq!(s.app.status_tick(), Some(status::MINUTE));
}

#[test]
fn status_settings_toggle_save_and_apply() {
    let mut s = titled();
    let mut rx = with_core(&mut s.app);
    let start = jiff::Timestamp::now() - jiff::SignedDuration::from_secs(3909);
    core_state(&mut s.app, running_since(start, "Website"));
    s.app.update(Message::OpenSettings);
    let id = open_kind(&mut s.app, WindowKind::Settings);
    let title = |app: &App| shown(app).title.clone();

    click(&mut s.app, id, ui::settings::SHOW_PROJECT);
    assert!(matches!(next_command(&mut rx), Command::SaveSettings(s) if s.show_project));
    assert!(title(&s.app).unwrap().starts_with("Website · 01:05:"));
    click(&mut s.app, id, ui::settings::SHOW_SECONDS);
    assert!(matches!(next_command(&mut rx), Command::SaveSettings(s) if !s.show_seconds));
    assert_eq!(title(&s.app).as_deref(), Some("Website · 01:05"));
    click(&mut s.app, id, ui::settings::SHOW_TIME);
    assert!(matches!(next_command(&mut rx), Command::SaveSettings(s) if !s.show_time));
    assert_eq!(title(&s.app), None, "icon only");
    assert!(
        !find(&s.app, id, ui::settings::SHOW_SECONDS),
        "hidden with the text off"
    );
}

#[test]
fn status_settings_only_where_the_title_shows() {
    let mut s = linux();
    s.app.update(Message::OpenSettings);
    let id = open_kind(&mut s.app, WindowKind::Settings);
    assert!(!find(&s.app, id, ui::settings::SHOW_TIME));
}

#[test]
fn app_commands_are_in_the_footer_only_without_a_tray() {
    let mut s = linux();
    let id = open_kind(&mut s.app, WindowKind::Main);
    for label in ["This month", "Settings", "About", "Quit"] {
        assert!(!find(&s.app, id, label), "no {label} with a tray");
    }

    let mut s = tray_app(
        Os::Linux,
        Err(Unavailable::NoHost("no watcher".into())),
        Settings::default(),
    );
    s.app.update(Message::CreateTray);
    let id = open_kind(&mut s.app, WindowKind::Main);
    for label in ["This month", "Settings", "About", "Quit"] {
        assert!(find(&s.app, id, label), "{label} without a tray");
    }
    let mut ui = iced_test::simulator(s.app.view(id));
    ui.click("Settings").unwrap();
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(matches!(messages.as_slice(), [Message::OpenSettings]));
}

#[test]
fn footer_without_a_tray_fits_every_width() {
    use tt_core::sync::connectivity::Connectivity;
    let mut s = tray_app(
        Os::Linux,
        Err(Unavailable::NoHost("no watcher".into())),
        Settings::default(),
    );
    s.app.update(Message::CreateTray);
    let id = open_kind(&mut s.app, WindowKind::Main);
    let delayed = Connectivity::Delayed {
        provider: "Clockify".into(),
        until: "2026-01-01T11:05:00Z".parse().unwrap(),
        pending: 2,
    };
    for (waiting, connectivity) in [
        (0, Connectivity::Online),
        (12, Connectivity::Online),
        (0, delayed.clone()),
        (12, delayed),
    ] {
        let mut st = state(vec![]);
        st.catch_up_waiting = waiting;
        st.provider_name = "Clockify".into();
        st.connectivity = connectivity;
        core_state(&mut s.app, st);
        let status = ui::status::text(&s.app.core_state.connectivity, s.app.options.time_format);
        let link = ui::catch_up_waiting(&s.app.core_state);
        for width in [400.0, 460.0, 520.0, 900.0] {
            let case = format!("{waiting} waiting, {status}, {width}");
            let mut ui = iced_test::Simulator::with_size(
                ui::style::iced_settings(),
                iced::Size::new(width, 420.0),
                s.app.view(id),
            );
            let mut bounds = |text: &str| ui.find(text).unwrap().bounds();
            for label in ["This month", "Settings", "About", "Quit", &status]
                .into_iter()
                .chain(link.as_deref())
            {
                let b = bounds(label);
                let needed = ui::style::text_width(label, ui::style::STYLE.small_text_size);
                assert!(b.x + b.width <= width, "{case}: {label} is outside: {b:?}");
                // Only a status wider than the window itself wraps.
                if needed < width - 2.0 * ui::style::STYLE.side {
                    assert!(b.width >= needed - 1.0, "{case}: {label} is cut: {b:?}");
                    assert!(b.height < 20.0, "{case}: {label} on one line: {b:?}");
                } else {
                    assert_eq!(label, status, "{case}");
                    assert!(b.height < 40.0, "{case}: {label} on two lines: {b:?}");
                }
            }
            if waiting == 0 && status.ends_with("Online") {
                let (quit, status) = (bounds("Quit"), bounds(&status));
                assert!((quit.y - status.y).abs() < 1.0, "{case}: one line");
            }
        }
    }
}

#[test]
fn break_controls_appear_only_with_use_breaks() {
    let mut s = linux();
    let mut rx = with_core(&mut s.app);
    // Local only supports breaks (one generic "Break"), but the setting is off.
    core_state(&mut s.app, running_since(jiff::Timestamp::now(), "Website"));
    let has_break = |s: &Setup| last_menu(s).items.iter().any(|i| i.label == "Take a break");
    assert!(!has_break(&s), "off by default");
    let main = open_kind(&mut s.app, WindowKind::Main);
    assert!(!find(&s.app, main, "Take a break"));
    let settings = open_kind(&mut s.app, WindowKind::Settings);
    assert!(find(&s.app, settings, ui::settings::USE_BREAKS));
    assert!(!find(&s.app, settings, ui::settings::IDLE_AS_BREAK));

    s.app.update(Message::UseBreaks(true));
    assert!(s.app.settings().use_breaks);
    assert!(has_break(&s), "tray item after turning it on");
    assert!(find(&s.app, settings, ui::settings::IDLE_AS_BREAK));
    commands(&mut rx); // the settings save
    click(&mut s.app, main, "Take a break");
    assert_eq!(
        next_command(&mut rx),
        Command::TakeBreak {
            break_type: tt_core::breaks::GENERIC.into(),
            at: None
        }
    );
    let id = last_menu(&s)
        .items
        .iter()
        .find(|i| i.label == "Take a break")
        .unwrap()
        .id
        .clone();
    pick(&mut s.app, &id);
    assert_eq!(
        next_command(&mut rx),
        Command::TakeBreak {
            break_type: tt_core::breaks::GENERIC.into(),
            at: None
        }
    );
    // On break: End break in the window and the tray.
    core_state(
        &mut s.app,
        AppState {
            running: Some(tt_core::breaks::entry(
                tt_core::breaks::GENERIC,
                jiff::Timestamp::now(),
                jiff::Timestamp::now(),
            )),
            ..AppState::default()
        },
    );
    click(&mut s.app, main, "End break");
    assert_eq!(next_command(&mut rx), Command::EndBreak { at: None });
    pick(&mut s.app, "end-break");
    assert_eq!(next_command(&mut rx), Command::EndBreak { at: None });
}

#[test]
fn provider_without_breaks_shows_no_break_controls() {
    let mut s = linux();
    let mut state = running_since(jiff::Timestamp::now(), "Website");
    state.capabilities.breaks = false;
    s.app.update(Message::UseBreaks(true));
    core_state(&mut s.app, state);
    assert!(
        !last_menu(&s)
            .items
            .iter()
            .any(|i| i.label == "Take a break")
    );
    let settings = open_kind(&mut s.app, WindowKind::Settings);
    assert!(!find(&s.app, settings, ui::settings::USE_BREAKS));
}

#[test]
fn break_overrun_notifies_once() {
    let mut s = linux();
    let lunch = tt_core::model::BreakType {
        id: "b".into(),
        name: "Coffee break".into(),
        planned_minutes: Some(15),
        paid: true,
    };
    let state = AppState {
        running: Some(tt_core::breaks::entry(
            "Coffee break",
            jiff::Timestamp::now() - jiff::SignedDuration::from_mins(16),
            jiff::Timestamp::now(),
        )),
        catalog: Arc::new(tt_core::model::Catalog {
            break_types: vec![lunch],
            ..Default::default()
        }),
        ..AppState::default()
    };
    // Only with "Use breaks" on.
    let off = core_state(&mut s.app, state.clone());
    assert!(
        !off.iter().any(|e| matches!(e, Effect::Notify { .. })),
        "{off:?}"
    );
    s.app.update(Message::UseBreaks(true));
    let effects = core_state(&mut s.app, state.clone());
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::Notify { title, .. } if title == "Coffee break is over")),
        "{effects:?}"
    );
    assert_eq!(core_state(&mut s.app, state), []);
    assert_eq!(s.app.update(Message::BreakDue), []);
}
