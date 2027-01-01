//! App updates.

use std::path::PathBuf;
use std::time::Duration;

use futures::FutureExt;
use futures::future::BoxFuture;
use tt_core::update::{Artifact, Offer, Version};

use super::*;
use crate::app::update::{State, ticks};
use crate::ui::update::{Msg, Phase};

/// Downloads `installer`; the other steps are sent as messages.
#[derive(Default)]
struct Fake {
    percents: Vec<u8>,
}

impl Updates for Fake {
    fn check(&self) -> BoxFuture<'static, Result<Checked, String>> {
        std::future::ready(Ok(Checked::UpToDate)).boxed()
    }

    fn download(
        &self,
        _: Update,
        mut progress: Box<dyn FnMut(u8) + Send>,
    ) -> BoxFuture<'static, Result<PathBuf, String>> {
        for percent in &self.percents {
            progress(*percent);
        }
        std::future::ready(Ok("installer".into())).boxed()
    }

    fn install(&self, _: InstallKind, _: PathBuf) -> BoxFuture<'static, Result<Installed, String>> {
        std::future::ready(Err("not used".into())).boxed()
    }
}

/// An app that can update itself, past the welcome window.
fn updating() -> (App, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(Deps {
        updates: Some(Arc::new(Fake::default())),
        ..deps(&dir)
    });
    app.settings.onboarding_done = true;
    (app, dir)
}

fn update(version: &str, kind: InstallKind) -> Update {
    Update {
        offer: Offer {
            version: version.parse().unwrap(),
            notes_url: "https://example.com/notes".into(),
            artifact: Artifact {
                url: "https://example.com/installer".into(),
                size: 1,
                signature: String::new(),
            },
        },
        kind,
    }
}

fn newer(version: &str) -> Checked {
    Checked::Newer(update(version, InstallKind::Msi))
}

fn checked(app: &mut App, result: Result<Checked, String>) -> Vec<Effect> {
    app.update(Message::UpdateChecked(Box::new(result)))
}

fn version(s: &str) -> Version {
    s.parse().unwrap()
}

/// The update window after a manual check with this result.
fn window_with(app: &mut App, result: Result<Checked, String>) -> window::Id {
    assert_eq!(
        app.update(Message::CheckForUpdates),
        [
            Effect::CheckForUpdates,
            Effect::OpenWindow(WindowKind::Update)
        ]
    );
    let id = open_kind(app, WindowKind::Update);
    assert!(find(app, id, "Checking for updates…"));
    assert_eq!(checked(app, result), []);
    id
}

/// Past "Install and restart" and the download.
fn installing(app: &mut App) -> window::Id {
    let id = window_with(app, Ok(newer("99.1.0")));
    assert_eq!(
        click(app, id, ui::update::INSTALL),
        [Effect::DownloadUpdate(update("99.1.0", InstallKind::Msi))]
    );
    assert_eq!(
        app.update(Message::UpdateDownloaded(Ok("file".into()))),
        [Effect::InstallUpdate(InstallKind::Msi, "file".into())]
    );
    id
}

#[test]
fn first_automatic_check_then_one_a_day() {
    let (mut app, _dir) = updating();
    assert_eq!(app.update(Message::UpdateTick), [Effect::CheckForUpdates]);
    assert_eq!(app.update(Message::UpdateTick), [], "one at a time");
    assert_eq!(checked(&mut app, Err("offline".into())), []);
    assert_eq!(
        app.update(Message::UpdateTick),
        [Effect::CheckForUpdates],
        "a failed check is repeated"
    );
    assert_eq!(checked(&mut app, Ok(Checked::UpToDate)), []);
    assert_eq!(app.update(Message::UpdateTick), [], "not due");
    // The tick after 24 hours, with an answer that took a minute.
    let ago = jiff::SignedDuration::from_mins(24 * 60 - 1);
    app.update.checked = Some(jiff::Timestamp::now() - ago);
    assert_eq!(app.update(Message::UpdateTick), [Effect::CheckForUpdates]);
}

#[test]
fn no_automatic_checks_when_off_or_without_updates() {
    let (mut app, _dir) = updating();
    assert!(app.checks_for_updates(), "on by default");
    app.update(Message::AutoUpdateCheck(false));
    assert!(!app.checks_for_updates());
    assert_eq!(app.update(Message::UpdateTick), []);
    window_with(&mut app, Ok(Checked::UpToDate));

    let (mut mobile, _dir) = super::app();
    assert!(!mobile.checks_for_updates());
    assert_eq!(mobile.update(Message::UpdateTick), []);
    assert_eq!(mobile.update(Message::CheckForUpdates), []);
}

#[test]
fn automatic_check_notifies_and_the_menu_opens_the_offer() {
    let (mut app, _dir) = updating();
    app.update(Message::UpdateTick);
    let effects = checked(&mut app, Ok(newer("99.1.0")));
    let notice = ui::update::notice(version("99.1.0"), true);
    assert_eq!(effects, [notice.into()], "no window by itself");
    assert_eq!(
        app.update.tray_item(),
        crate::tray::UpdateItem::Install(version("99.1.0"))
    );
    assert_eq!(
        app.update(Message::Tray(TrayEvent::Menu("update".into()))),
        [Effect::OpenWindow(WindowKind::Update)]
    );
    let id = open_kind(&mut app, WindowKind::Update);
    assert!(find(&app, id, "Stint 99.1.0 is available"));
    // Later: still in the menu.
    click(&mut app, id, ui::update::LATER);
    assert_eq!(
        app.update.tray_item(),
        crate::tray::UpdateItem::Install(version("99.1.0"))
    );
}

#[test]
fn without_a_tray_the_offer_opens_by_itself() {
    let (mut app, _dir) = updating();
    app.tray = TrayState::Absent(Unavailable::NoHost(String::new()));
    app.update(Message::UpdateTick);
    let notice = ui::update::notice(version("99.1.0"), false);
    assert!(!notice.body.contains("menu"));
    assert_eq!(
        checked(&mut app, Ok(newer("99.1.0"))),
        [notice.into(), Effect::OpenWindow(WindowKind::Update)]
    );
    let id = open_kind(&mut app, WindowKind::Update);
    assert!(find(&app, id, ui::update::INSTALL));
}

#[test]
fn skipped_version_is_offered_only_by_hand() {
    let (mut app, _dir) = updating();
    let id = window_with(&mut app, Ok(newer("99.1.0")));
    assert_eq!(
        click(&mut app, id, ui::update::SKIP),
        [Effect::CloseWindow(id)]
    );
    assert_eq!(app.settings.skipped_version, Some(version("99.1.0")));
    assert_eq!(app.update.tray_item(), crate::tray::UpdateItem::Check);

    assert_eq!(checked(&mut app, Ok(newer("99.1.0"))), []);
    assert_eq!(checked(&mut app, Ok(newer("99.2.0"))).len(), 1);
    let id = window_with(&mut app, Ok(newer("99.1.0")));
    assert!(find(&app, id, "Stint 99.1.0 is available"));
}

#[test]
fn manual_check_shows_every_result() {
    for (result, text) in [
        (Ok(Checked::UpToDate), "Stint is up to date"),
        (Ok(Checked::Unavailable), "Updates are not available"),
        (Ok(Checked::Replaced), "A new version is installed"),
        (Err("No network".to_owned()), "No network"),
        (Err("No network".to_owned()), "Checking for updates failed"),
    ] {
        let (mut app, _dir) = updating();
        let id = window_with(&mut app, result);
        assert!(find(&app, id, text), "{text}");
        assert_eq!(app.title(id), "Update — Stint - Time Tracker");
        assert_eq!(click(&mut app, id, "Close"), [Effect::CloseWindow(id)]);
    }
}

#[test]
fn open_window_shows_what_a_later_check_found() {
    let (mut app, _dir) = updating();
    let id = window_with(&mut app, Ok(Checked::UpToDate));
    let notice = ui::update::notice(version("99.1.0"), true);
    assert_eq!(checked(&mut app, Ok(newer("99.1.0"))), [notice.into()]);
    assert!(find(&app, id, "Stint 99.1.0 is available"));

    assert_eq!(checked(&mut app, Ok(newer("99.1.0"))), [], "already shown");
    let notice = ui::update::notice(version("99.2.0"), true);
    assert_eq!(checked(&mut app, Ok(newer("99.2.0"))), [notice.into()]);
    assert!(find(&app, id, "Stint 99.2.0 is available"));
}

#[test]
fn packages_offer_the_release_page() {
    let (mut app, _dir) = updating();
    let update = Checked::Newer(update("99.1.0", InstallKind::Deb));
    let id = window_with(&mut app, Ok(update));
    assert!(!find(&app, id, ui::update::INSTALL));
    assert_eq!(app.update(Message::Update(Msg::Install)), []);
    assert_eq!(
        click(&mut app, id, ui::update::OPEN_PAGE),
        [
            Effect::OpenUrl("https://example.com/notes".into()),
            Effect::CloseWindow(id)
        ]
    );
}

#[test]
fn running_entry_is_mentioned() {
    let (mut app, _dir) = updating();
    let _rx = with_core(&mut app);
    let id = window_with(&mut app, Ok(newer("99.1.0")));
    assert!(!find(&app, id, ui::update::KEEPS_RUNNING));
    core_state(&mut app, running_since(jiff::Timestamp::now(), "Website"));
    assert!(find(&app, id, ui::update::KEEPS_RUNNING));

    assert!(!find(&app, id, ui::update::ENDS_POMODORO));
    app.update(Message::Pomodoro(crate::ui::pomodoro::Msg::Enabled(true)));
    app.update(Message::Pomodoro(crate::ui::pomodoro::Msg::Start));
    assert!(find(&app, id, ui::update::ENDS_POMODORO));
}

#[test]
fn closing_the_window_cancels_the_download() {
    let (mut app, _dir) = updating();
    let id = window_with(&mut app, Ok(newer("99.1.0")));
    let effects = click(&mut app, id, ui::update::INSTALL);
    let _task = app.perform(effects);
    app.update(Message::UpdateProgress(42));
    assert!(find(&app, id, "42%"));
    let download = app.update.download.clone().unwrap();
    // A second request only shows the progress.
    assert_eq!(
        app.update(Message::CheckForUpdates),
        [Effect::FocusWindow(id)]
    );
    assert!(!download.is_aborted());
    click(&mut app, id, ui::update::CANCEL);
    assert!(download.is_aborted());
    assert_eq!(app.update(Message::UpdateDownloaded(Ok("file".into()))), []);
}

#[test]
fn no_automatic_check_during_an_update() {
    let (mut app, _dir) = updating();
    installing(&mut app);
    app.update.checked = None;
    assert_eq!(app.update(Message::UpdateTick), []);
}

#[test]
fn download_reports_progress_then_the_file() {
    let (mut app, _dir) = updating();
    app.update = State::new(Some(Arc::new(Fake {
        percents: vec![1, 50],
    })));
    let task = app.update.download_task(update("99.1.0", InstallKind::Msi));
    let messages: Vec<_> = futures::executor::block_on(
        iced_test::runtime::task::into_stream(task)
            .unwrap()
            .filter_map(async |action| match action {
                iced_test::runtime::Action::Output(message) => Some(message),
                _ => None,
            })
            .collect(),
    );
    assert!(
        matches!(
            &messages[..],
            [
                Message::UpdateProgress(1),
                Message::UpdateProgress(50),
                Message::UpdateDownloaded(Ok(file))
            ] if file == "installer"
        ),
        "{messages:?}"
    );
}

#[test]
fn installed_update_starts_as_the_last_step_of_quitting() {
    let (mut app, _dir) = updating();
    let mut rx = with_core(&mut app);
    let id = installing(&mut app);
    let after_quit = AfterQuit {
        program: "installer".into(),
        args: vec![],
    };
    assert_eq!(
        app.update(Message::UpdateInstalled(Ok(Installed::Quit(
            after_quit.clone()
        )))),
        [Effect::CloseWindow(id), Effect::StartQuitTimer],
        "data is saved first"
    );
    assert_eq!(next_command(&mut rx), Command::Quit);
    assert_eq!(
        app.update(Message::Core(worker::Event::Stopped)),
        [Effect::StartAfterQuit(after_quit), Effect::Exit]
    );
}

#[test]
fn quitting_during_the_install_does_not_start_the_app_again() {
    let (mut app, _dir) = updating();
    let mut rx = with_core(&mut app);
    installing(&mut app);
    app.update(Message::TerminateRequested);
    assert_eq!(next_command(&mut rx), Command::Quit);
    let after_quit = AfterQuit {
        program: "installer".into(),
        args: vec![],
    };
    let installed = Ok(Installed::Quit(after_quit));
    assert_eq!(app.update(Message::UpdateInstalled(installed.clone())), []);
    assert_eq!(
        app.update(Message::Core(worker::Event::Stopped)),
        [Effect::ReplyTerminate]
    );

    // The app already quits for the update.
    for (quit, last) in [
        (Message::TerminateRequested, Effect::ReplyTerminate),
        (Message::Quit, Effect::Exit),
    ] {
        let (mut app, _dir) = updating();
        let _rx = with_core(&mut app);
        installing(&mut app);
        app.update(Message::UpdateInstalled(installed.clone()));
        assert_eq!(app.update(quit), []);
        assert_eq!(app.update(Message::Core(worker::Event::Stopped)), [last]);
    }
}

#[test]
fn install_goes_on_with_the_window_closed_and_shows_problems() {
    for (result, text) in [
        (Err("Not installed".to_owned()), "Not installed"),
        (Ok(Installed::OpenedImage), "Finish the update by hand"),
    ] {
        let (mut app, _dir) = updating();
        let id = installing(&mut app);
        app.update(Message::CloseRequested(id));
        assert!(matches!(app.update.phase, Phase::Installing(_)));
        assert_eq!(
            app.update(Message::UpdateInstalled(result)),
            [Effect::OpenWindow(WindowKind::Update)]
        );
        let id = open_kind(&mut app, WindowKind::Update);
        assert!(find(&app, id, text), "{text}");
    }
}

#[test]
fn failed_download_is_shown() {
    let (mut app, _dir) = updating();
    let id = window_with(&mut app, Ok(newer("99.1.0")));
    click(&mut app, id, ui::update::INSTALL);
    app.update(Message::UpdateDownloaded(Err("Cut off".into())));
    assert!(find(&app, id, "Cut off"));
}

#[test]
fn settings_have_the_toggle_and_the_button_only_with_updates() {
    let (mut app, _dir) = updating();
    let _rx = with_core(&mut app);
    let id = open_kind(&mut app, WindowKind::Settings);
    click(&mut app, id, ui::settings::AUTO_UPDATE_CHECK);
    assert!(!app.settings.auto_update_check);
    assert!(click(&mut app, id, ui::update::CHECK).contains(&Effect::CheckForUpdates));

    let (mut without, _dir) = super::app();
    let id = open_kind(&mut without, WindowKind::Settings);
    assert!(!find(&without, id, ui::settings::AUTO_UPDATE_CHECK));
    assert!(!find(&without, id, ui::update::CHECK));
}

#[tokio::test(start_paused = true)]
async fn ticks_come_after_half_a_minute_and_then_hourly() {
    let start = tokio::time::Instant::now();
    let mut ticks = Box::pin(ticks());
    for due in [30, 30 + 3600, 30 + 2 * 3600] {
        assert!(matches!(ticks.next().await, Some(Message::UpdateTick)));
        let passed = start.elapsed();
        let due = Duration::from_secs(due);
        assert!(passed >= due && passed < due + Duration::from_secs(1));
    }
}
