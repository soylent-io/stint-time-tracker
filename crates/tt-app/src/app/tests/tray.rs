//! Tray and menu bar lifecycle.

use std::sync::{Arc, Mutex};

use tt_core::timer::{RecentProject, StartRequest};
use tt_platform::tray::ItemKind;

use super::*;

/// An app whose tray factory records menus, or fails with `tray`'s error.
fn tray_app(os: Os, tray: Result<(), Unavailable>, settings: Settings) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let recorder = Recorder::default();
    let menus = recorder.menus.clone();
    let deps = Deps {
        settings,
        os,
        tray: Box::new(move || tray.map(|()| Box::new(recorder) as Box<dyn Tray>)),
        ..deps(&dir)
    };
    let (app, boot) = App::boot(deps);
    Setup {
        app,
        boot,
        menus,
        _dir: dir,
    }
}

struct Setup {
    app: App,
    boot: Vec<Effect>,
    menus: Arc<Mutex<Vec<TrayMenu>>>,
    _dir: tempfile::TempDir,
}

/// Linux, tray created.
fn linux() -> Setup {
    let mut s = tray_app(Os::Linux, Ok(()), Settings::default());
    s.app.update(Message::CreateTray);
    s
}

fn last_menu(s: &Setup) -> TrayMenu {
    s.menus
        .lock()
        .unwrap()
        .last()
        .cloned()
        .expect("a menu was set")
}

fn pick(app: &mut App, id: &str) -> Vec<Effect> {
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
        tray: Box::new(move || {
            *count.lock().unwrap() += 1;
            Ok(Box::new(Recorder::default()))
        }),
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
    assert_eq!(last_menu(&s).items[0].label, "Not tracking");
    let count = s.menus.lock().unwrap().len();

    let mut entry = tt_core::model::TimeEntry::started(jiff::Timestamp::now());
    entry.project = Some("Website".into());
    let running = AppState {
        running: Some(entry),
        ..AppState::default()
    };
    core_state(&mut s.app, running.clone());
    let menu = last_menu(&s);
    assert!(menu.items[0].label.starts_with("Website — since "));
    assert!(menu.items[1].enabled, "Stop enabled");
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
    assert_eq!(pick(&mut s.app, "start-form"), [Effect::FocusWindow(id)]);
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
    assert!(matches!(s.app.tray, TrayState::Removed));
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
        s.app.update(Message::CloseMainWindow),
        [Effect::CloseWindow(id)]
    );
    assert_eq!(s.app.lifecycle, Lifecycle::Running);

    // macOS menu-bar-only opens no window at launch; without a tray it must.
    let mut s = tray_app(Os::MacOs, no_host(), Settings::default());
    assert_eq!(s.boot, [Effect::CreateTray]);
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
    assert_eq!(s.boot, [Effect::CreateTray]);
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
        [Effect::CreateTray, Effect::OpenWindow(WindowKind::Main)]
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
    assert_eq!(menu.items[0].label, "Not tracking");
    let ItemKind::Submenu(items) = &menu.items[2].kind else {
        panic!("Start is a submenu")
    };
    assert_eq!(items[0].label, "Acme / Website");

    pick(&mut s.app, &items[0].id);
    pump(&mut s.app, &mut events, |a| running_project(a).is_some()).await;
    let running = s.app.core_state().running.clone().unwrap();
    assert_eq!(running.client.as_deref(), Some("Acme"));
    assert_eq!(running.project.as_deref(), Some("Website"));
    assert_eq!(running.description, "");
    assert!(last_menu(&s).items[0].label.starts_with("Website — since "));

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
