//! Mobile: leaving and returning, notices for the time in between, the
//! Pomodoro after a restart, and the notification permission.

use jiff::{SignedDuration, Timestamp};
use tt_core::model::Catalog;
use tt_core::phone_state::PhoneState;
use tt_core::pomodoro::{BreakBehavior, PhaseKind};
use tt_platform::notify::Permission;

use super::screens::phone_deps;
use super::*;
use crate::app::background::later;
use crate::ui::pomodoro::Msg;

fn ago(minutes: i64) -> Timestamp {
    Timestamp::now() - SignedDuration::from_mins(minutes)
}

/// A phone's app on the files in `dir`, as after a start by the system.
fn launch(dir: &tempfile::TempDir, os: Os) -> (App, tokio::sync::mpsc::UnboundedReceiver<Command>) {
    let mut deps = phone_deps(dir, os);
    deps.phone_state_file = Some(dir.path().join("phone.json"));
    deps.settings.pomodoro.enabled = true;
    deps.settings.use_breaks = true;
    let (mut app, effects) = App::boot(deps);
    assert!(
        effects.contains(&Effect::ScheduleNotices(vec![])),
        "leftovers of the run before are withdrawn"
    );
    let mut rx = with_core(&mut app);
    open_kind(&mut app, WindowKind::Main);
    commands(&mut rx);
    (app, rx)
}

/// Updates and saves the phone state as the effects ask.
fn update(app: &mut App, message: Message) -> Vec<Effect> {
    let mut effects = app.update(message);
    let all = effects.len();
    effects.retain(|e| *e != Effect::SavePhoneState);
    match all - effects.len() {
        0 => {}
        1 => app.background.save(),
        n => panic!("saved {n} times"),
    }
    effects
}

/// When the system announces something, and the titles; `None`: no change.
fn scheduled(effects: &[Effect]) -> Option<Vec<(Timestamp, &str)>> {
    effects.iter().find_map(|e| match e {
        Effect::ScheduleNotices(notices) => Some(
            notices
                .iter()
                .map(|(due, n)| (*due, n.title.as_str()))
                .collect(),
        ),
        _ => None,
    })
}

fn notifies(effects: &[Effect]) -> bool {
    effects.iter().any(|e| matches!(e, Effect::Notify { .. }))
}

fn lunch_state(running: Option<Timestamp>) -> AppState {
    let mut state = AppState {
        catalog: Catalog {
            break_types: vec![crate::tray::break_type("Lunch", 30)],
            ..Catalog::default()
        }
        .into(),
        ..running_since(Timestamp::now(), "Website")
    };
    if let Some(start) = running {
        state.running = Some(tt_core::breaks::entry("Lunch", start, start));
    }
    state
}

#[test]
fn leaving_and_returning_tell_core_and_show_the_full_time() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, mut rx) = launch(&dir, Os::Ios);
    core_state(&mut app, running_since(ago(120), "Website"));
    assert!(app.status_tick().is_some());
    commands(&mut rx);

    let effects = update(&mut app, Message::Suspended);
    assert_eq!(effects, [Effect::ExtraTime(true)]);
    assert_eq!(next_command(&mut rx), Command::Suspended);
    assert_eq!(app.status_tick(), None, "nothing ticks unseen");
    let flushed = Message::Core(worker::Event::Flushed);
    assert_eq!(update(&mut app, flushed), [Effect::ExtraTime(false)]);

    app.now = ago(120);
    let effects = update(&mut app, Message::Resumed);
    assert_eq!(rx.try_recv(), Ok(Command::WindowOpened));
    assert!(effects.contains(&Effect::DetectTimeFormat));
    assert!(app.status_tick().is_some());
    assert!(Timestamp::now().duration_since(app.now) < SignedDuration::from_secs(5));
    assert_eq!(app.windows.idle, WindowState::Closed, "no question");
}

#[test]
fn no_question_after_a_restart_on_a_phone() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, mut rx) = launch(&dir, Os::Android);
    commands(&mut rx);
    core_state(&mut app, running_since(ago(600), "Website"));
    assert!(app.idle_prompt.is_none());
    assert_eq!(commands(&mut rx), [], "the entry is left alone");
}

#[test]
fn leaving_before_core_is_ready_pauses_it_later() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(phone_deps(&dir, Os::Ios));
    open(&mut app);
    assert_eq!(app.update(Message::Suspended), []);
    let mut rx = with_core(&mut app);
    assert_eq!(commands(&mut rx), [Command::Suspended]);
}

#[test]
fn phase_ends_are_scheduled_only_while_away() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _rx) = launch(&dir, Os::Android);
    core_state(&mut app, running_since(ago(1), "Website"));
    for msg in [Msg::Start, Msg::Skip] {
        let effects = update(&mut app, Message::Pomodoro(msg));
        assert_eq!(scheduled(&effects), None, "on the screen");
    }
    // Skipped to the break: work comes next.
    let due = app.pomodoro.due().unwrap();
    let effects = update(&mut app, Message::Suspended);
    let list = scheduled(&effects).unwrap();
    assert_eq!(list.len(), tt_core::pomodoro::UPCOMING);
    assert_eq!(list[0], (due, "Work — 25 min"));
    // Nothing new while away: neither again nor by the app itself.
    let effects = update(&mut app, Message::PomodoroDue);
    assert_eq!(effects, []);

    let effects = update(&mut app, Message::Resumed);
    assert_eq!(scheduled(&effects), Some(vec![]), "withdrawn on return");
    update(&mut app, Message::Pomodoro(Msg::Stop));
    let effects = update(&mut app, Message::Suspended);
    assert_eq!(scheduled(&effects), None, "nothing to announce");
}

#[test]
fn a_planned_break_is_announced_once() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _rx) = launch(&dir, Os::Ios);
    let start = ago(10);
    core_state(&mut app, lunch_state(Some(start)));
    let effects = update(&mut app, Message::Suspended);
    let over = start + SignedDuration::from_mins(30);
    assert_eq!(scheduled(&effects), Some(vec![(over, "Lunch is over")]));
    // Ended on another device meanwhile.
    let effects = core_state(&mut app, lunch_state(None));
    assert_eq!(scheduled(&effects), Some(vec![]));

    // The system told while the app was away; the app does not repeat it.
    core_state(&mut app, lunch_state(Some(ago(31))));
    let effects = update(&mut app, Message::Resumed);
    assert!(!notifies(&effects), "{effects:?}");
    assert!(!notifies(&update(&mut app, Message::BreakDue)));
}

#[test]
fn a_break_that_ends_on_the_screen_is_announced_by_the_app() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _rx) = launch(&dir, Os::Ios);
    app.update(Message::Suspended);
    app.update(Message::Resumed);
    let effects = core_state(&mut app, lunch_state(Some(ago(30))));
    assert!(notifies(&effects), "{effects:?}");
}

#[test]
fn return_in_a_later_phase_leaves_the_entry_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, mut rx) = launch(&dir, Os::Ios);
    app.settings.pomodoro.break_behavior = BreakBehavior::PauseTracking;
    core_state(&mut app, running_since(ago(40), "Website"));
    // The work phase ended seconds before the return.
    let start = ago(25) - SignedDuration::from_secs(10);
    app.update(Message::Suspended);
    app.pomodoro.start(start, &app.settings.pomodoro);
    commands(&mut rx);
    let effects = update(&mut app, Message::Resumed);
    assert!(!notifies(&effects), "{effects:?}");
    let phase = app.pomodoro.phase().unwrap();
    assert_eq!(phase.kind, PhaseKind::ShortBreak);
    assert_eq!(phase.ends_at, start + SignedDuration::from_mins(30));
    assert_eq!(commands(&mut rx), []);
}

#[test]
fn the_pomodoro_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    // Within the phase, after one phase end and after several.
    for (minutes, kind, number) in [
        (10, PhaseKind::Work, 1),
        (27, PhaseKind::ShortBreak, 1),
        (61, PhaseKind::Work, 3),
    ] {
        let (mut app, _rx) = launch(&dir, Os::Android);
        let start = ago(minutes);
        core_state(&mut app, running_since(start, "Website"));
        app.pomodoro.start(start, &app.settings.pomodoro);
        update(&mut app, Message::Tick);

        let (mut app, mut rx) = launch(&dir, Os::Android);
        assert!(!app.may_act(), "waits for what runs");
        assert_eq!(update(&mut app, Message::PomodoroDue), []);
        core_state(&mut app, running_since(start, "Website"));
        assert!(app.may_act());
        commands(&mut rx);
        let effects = update(&mut app, Message::PomodoroDue);
        assert!(!notifies(&effects), "the system told");
        let phase = app.pomodoro.phase().unwrap();
        assert_eq!((phase.kind, phase.number), (kind, number), "{minutes} min");
        assert_eq!(commands(&mut rx), []);

        // Stopped: gone for the next start as well.
        update(&mut app, Message::Pomodoro(Msg::Stop));
        let (app, _rx) = launch(&dir, Os::Android);
        assert!(app.pomodoro.phase().is_none());
    }
    std::fs::write(dir.path().join("phone.json"), "no json").unwrap();
    let (app, _rx) = launch(&dir, Os::Android);
    assert!(app.pomodoro.phase().is_none());
}

#[test]
fn a_desktop_keeps_no_pomodoro_and_schedules_nothing() {
    let (mut app, _dir) = app();
    app.settings.pomodoro.enabled = true;
    core_state(&mut app, running_since(ago(1), "Website"));
    let effects = app.update(Message::Pomodoro(Msg::Start));
    assert_eq!(effects, []);
    assert!(app.pomodoro.phase().is_some());
}

#[test]
fn permission_is_asked_for_once_and_a_refusal_shows_in_settings() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _rx) = launch(&dir, Os::Android);
    update(&mut app, Message::Notifications(Permission::Unasked));
    core_state(&mut app, running_since(ago(1), "Website"));
    app.update(Message::OpenSettings);
    let WindowState::Open(id) = app.window() else {
        panic!("not open")
    };
    assert!(!find(&app, id, ui::settings::NOTIFICATIONS_OFF));

    let effects = update(&mut app, Message::Pomodoro(Msg::Start));
    assert_eq!(effects, [Effect::AskNotifications]);
    assert!(PhoneState::load(&dir.path().join("phone.json")).asked_notifications);
    update(&mut app, Message::Notifications(Permission::Denied));
    assert!(find(&app, id, ui::settings::NOTIFICATIONS_OFF));
    let effects = update(&mut app, Message::Pomodoro(Msg::Start));
    assert_eq!(effects, [], "asked once");
    // Read again on return, after a visit to the phone's settings.
    let effects = update(&mut app, Message::WindowFocused(window::Id::unique()));
    assert!(effects.contains(&Effect::CheckNotifications { asked: true }));
    update(&mut app, Message::Notifications(Permission::Granted));
    assert!(!find(&app, id, ui::settings::NOTIFICATIONS_OFF));
}

#[test]
fn a_planned_break_asks_for_permission_too() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _rx) = launch(&dir, Os::Ios);
    core_state(&mut app, lunch_state(None));
    let take = |name: &str| Message::Running(ui::running_entry::Msg::TakeBreak(name.into()));
    update(&mut app, Message::Notifications(Permission::Unasked));
    assert_eq!(update(&mut app, take("Coffee")), [], "no planned end");
    assert_eq!(update(&mut app, take("Lunch")), [Effect::AskNotifications]);
}

#[test]
fn the_system_gets_only_what_is_still_to_come() {
    let now = Timestamp::now();
    let notice = |title: &str| tt_core::Notice {
        title: title.into(),
        body: "b".into(),
    };
    let minute = SignedDuration::from_mins(1);
    let list = later(
        vec![
            (now - minute, notice("past")),
            (now, notice("now")),
            (now + minute, notice("later")),
        ],
        now,
    );
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].title, "later");
    assert_eq!(list[0].after, Duration::from_mins(1));
}
