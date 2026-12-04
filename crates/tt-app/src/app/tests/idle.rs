//! Idle detection: OS readings into the machine, commands, prompt, tray.

use std::time::Duration;

use jiff::Timestamp;
use tt_core::idle::{IdleAction, IdleSettings, Trigger};
use tt_core::model::TimeEntry;
use tt_core::timer::StartRequest;
use tt_core::worker::Change;
use tt_platform::idle::SessionEvent;

use super::*;
use crate::ui::idle_prompt::{self, Msg as PromptMsg};

/// `hm` local time, so shown clock times match in any time zone.
fn ts(hm: &str) -> Timestamp {
    format!("2026-11-02T{hm}:00")
        .parse::<jiff::civil::DateTime>()
        .unwrap()
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .unwrap()
        .timestamp()
}

fn running_entry() -> TimeEntry {
    let mut e = TimeEntry::started(ts("09:00"));
    e.project = Some("Website".into());
    e.description = "Landing page".into();
    e
}

struct Idle {
    app: App,
    rx: tokio::sync::mpsc::UnboundedReceiver<Command>,
    dir: tempfile::TempDir,
}

/// App with a core, a running entry and these idle settings.
fn idle_app(idle: IdleSettings) -> Idle {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(Deps {
        settings: Settings {
            idle,
            onboarding_done: true,
            ..Settings::default()
        },
        idle_tick_file: Some(dir.path().join("idle-tick")),
        ..deps(&dir)
    });
    app.update(Message::CreateTray);
    app.update(Message::IdleSource(Ok(
        crate::app::idle::SharedSource::new(Box::new(NoInput)),
    )));
    let rx = with_core(&mut app);
    core_state(
        &mut app,
        AppState {
            running: Some(running_entry()),
            ..AppState::default()
        },
    );
    Idle { app, rx, dir }
}

/// An idle source for tests (readings are sent as messages instead).
struct NoInput;

impl tt_platform::idle::IdleSource for NoInput {
    fn idle_time(&mut self) -> Result<Duration, String> {
        Ok(Duration::ZERO)
    }

    fn name(&self) -> &'static str {
        "test"
    }
}

fn actions(i: IdleAction) -> IdleSettings {
    IdleSettings {
        inactivity: i,
        ..IdleSettings::default()
    }
}

/// Idle reading at `hm` with the last input at `input`.
fn read(app: &mut App, hm: &str, input: &str) -> Vec<Effect> {
    let idle = ts(hm).duration_since(ts(input)).unsigned_abs();
    app.update(Message::IdleRead(ts(hm), Ok(idle)))
}

fn copy(start: Option<Timestamp>) -> Command {
    Command::Start {
        request: StartRequest {
            start,
            ..StartRequest::again(&running_entry())
        },
        mode: None,
    }
}

/// Idle from 10:12, the core stops the entry, the user is back at 10:59.
fn away_and_back(i: &mut Idle) -> Vec<Effect> {
    read(&mut i.app, "10:20", "10:12");
    assert_eq!(
        commands(&mut i.rx),
        [Command::Stop {
            end: Some(ts("10:12"))
        }]
    );
    core_state(&mut i.app, AppState::default());
    read(&mut i.app, "10:59", "10:59")
}

#[test]
fn pause_stops_shows_paused_and_resumes_with_a_copy() {
    let mut i = idle_app(actions(IdleAction::Pause));
    read(&mut i.app, "10:20", "10:12");
    assert_eq!(
        commands(&mut i.rx),
        [Command::Stop {
            end: Some(ts("10:12"))
        }]
    );
    core_state(&mut i.app, AppState::default());
    // The tray shows the paused state with the time frozen at idle start.
    let shown = i.app.tray_status.as_ref().unwrap();
    assert_eq!(shown.title.as_deref(), Some("‖ 01:12:00"));
    assert_eq!(shown.tooltip, "Paused: Website — 01:12");
    assert_eq!(
        shown.icon,
        status::icon(Os::Linux, status::TrackState::Paused, false)
    );
    i.app.now = ts("10:20");
    assert_eq!(i.app.idle_poll_interval(), Some(tt_core::idle::POLL_AWAY));

    read(&mut i.app, "10:59", "10:59");
    assert_eq!(commands(&mut i.rx), [copy(Some(ts("10:59")))]);
}

#[test]
fn ask_shows_the_prompt_and_each_answer_acts() {
    // Resume.
    let mut i = idle_app(IdleSettings::default());
    let effects = away_and_back(&mut i);
    assert!(effects.contains(&Effect::OpenWindow(WindowKind::Idle)));
    assert!(effects.iter().any(
        |e| matches!(e, Effect::Notify { title, .. } if title.starts_with("You were away 00:47"))
    ));
    let id = open_kind(&mut i.app, WindowKind::Idle);
    assert!(find(&i.app, id, "Website was stopped at 10:12."));
    let effects = click(&mut i.app, id, idle_prompt::RESUME);
    assert!(effects.contains(&Effect::CloseWindow(id)), "prompt closes");
    assert_eq!(commands(&mut i.rx), [copy(None)]);

    // Keep idle time: from idle start, no gap.
    let mut i = idle_app(IdleSettings::default());
    away_and_back(&mut i);
    let id = open_kind(&mut i.app, WindowKind::Idle);
    click(&mut i.app, id, idle_prompt::KEEP);
    assert_eq!(commands(&mut i.rx), [copy(Some(ts("10:12")))]);

    // Stay stopped.
    let mut i = idle_app(IdleSettings::default());
    away_and_back(&mut i);
    let id = open_kind(&mut i.app, WindowKind::Idle);
    click(&mut i.app, id, idle_prompt::STAY_STOPPED);
    assert_eq!(commands(&mut i.rx), []);
    assert!(i.app.idle_prompt.is_none());
}

#[test]
fn ask_assign_creates_the_idle_entry_then_resumes() {
    for then_resume in [true, false] {
        let mut i = idle_app(IdleSettings::default());
        away_and_back(&mut i);
        let id = open_kind(&mut i.app, WindowKind::Idle);
        click(&mut i.app, id, idle_prompt::ASSIGN);
        i.app.update(Message::IdlePrompt(PromptMsg::Names(
            ui::names::Msg::Project(ui::names::Pick(Some("Meetings".into()))),
        )));
        i.app.update(Message::IdlePrompt(PromptMsg::Description(
            "Client call".into(),
        )));
        if !then_resume {
            click(&mut i.app, id, idle_prompt::THEN_RESUME);
        }
        click(&mut i.app, id, idle_prompt::CONFIRM);
        let sent = commands(&mut i.rx);
        let Command::Change(Change::New { entry, mode: None }) = &sent[0] else {
            panic!("{sent:?}")
        };
        assert_eq!((entry.start, entry.end), (ts("10:12"), Some(ts("10:59"))));
        assert_eq!(entry.project.as_deref(), Some("Meetings"));
        assert_eq!(entry.description, "Client call");
        if then_resume {
            assert_eq!(sent[1..], [copy(None)]);
        } else {
            assert_eq!(sent.len(), 1);
        }
    }
}

#[test]
fn closing_the_prompt_leaves_the_entry_ended() {
    let mut i = idle_app(IdleSettings::default());
    away_and_back(&mut i);
    let id = open_kind(&mut i.app, WindowKind::Idle);
    i.app.update(Message::CloseRequested(id));
    assert!(i.app.idle_prompt.is_none());
    assert_eq!(commands(&mut i.rx), []);
    assert_eq!(i.app.window_state(WindowKind::Idle), WindowState::Closed);
}

#[test]
fn notify_keeps_the_entry_running() {
    let mut i = idle_app(actions(IdleAction::Notify));
    let effects = read(&mut i.app, "10:20", "10:12");
    assert!(effects.contains(&Effect::Notify {
        title: "Idle since 10:12".into(),
        body: "The timer is still running.".into(),
    }));
    assert_eq!(commands(&mut i.rx), []);
}

#[test]
fn sleep_stops_at_the_sleep_time() {
    let mut i = idle_app(IdleSettings {
        sleep: IdleAction::Stop,
        ..IdleSettings::default()
    });
    i.app
        .update(Message::Session(SessionEvent::Sleep, ts("12:30")));
    assert_eq!(
        commands(&mut i.rx),
        [Command::Stop {
            end: Some(ts("12:30"))
        }]
    );
    core_state(&mut i.app, AppState::default());
    i.app
        .update(Message::Session(SessionEvent::Wake, ts("13:15")));
    assert_eq!(commands(&mut i.rx), [], "nothing starts on wake");
}

#[test]
fn readings_while_tracking_record_the_tick_and_nothing_polls_when_idle() {
    let mut i = idle_app(IdleSettings::default());
    assert_eq!(i.app.idle_poll_interval(), Some(tt_core::idle::POLL_ACTIVE));
    let effects = read(&mut i.app, "10:00", "09:59");
    let file = i.dir.path().join("idle-tick");
    assert_eq!(effects, [Effect::RecordTick(file.clone(), ts("10:00"))]);
    // A previous run's tick is read back at start.
    std::fs::write(&file, ts("10:00").to_string()).unwrap();
    assert_eq!(crate::app::idle::read_tick(&file), Some(ts("10:00")));

    core_state(&mut i.app, AppState::default());
    assert_eq!(i.app.idle_poll_interval(), None, "not tracking");
    assert_eq!(
        i.app.update(Message::IdleRead(
            ts("11:00"),
            Ok(Duration::from_secs(3600))
        )),
        []
    );
}

#[test]
fn settings_change_idle_actions_and_show_unavailability() {
    let mut i = idle_app(IdleSettings::default());
    i.app.update(Message::OpenSettings);
    let id = open_kind(&mut i.app, WindowKind::Settings);
    assert!(!find(&i.app, id, ui::settings::IDLE_UNAVAILABLE));
    i.app
        .update(Message::IdleAction(Trigger::Lock, IdleAction::None));
    i.app.update(Message::IdleThreshold(15));
    let saved: Vec<_> = commands(&mut i.rx)
        .into_iter()
        .filter_map(|c| match c {
            Command::SaveSettings(s) => Some(s.idle),
            _ => None,
        })
        .collect();
    assert_eq!(saved.last().unwrap().lock, IdleAction::None);
    assert_eq!(saved.last().unwrap().threshold_minutes, 15);

    i.app.update(Message::IdleSource(Err(
        "the compositor lacks ext-idle-notify-v1".into(),
    )));
    let text = format!(
        "{}: the compositor lacks ext-idle-notify-v1. Sleep and screen lock still apply.",
        ui::settings::IDLE_UNAVAILABLE
    );
    assert!(find(&i.app, id, &text));
    assert_eq!(i.app.idle_poll_interval(), None, "no source: no polling");
    // Sleep and lock still apply.
    i.app
        .update(Message::Session(SessionEvent::Sleep, ts("12:30")));
    assert_eq!(
        commands(&mut i.rx),
        [Command::Stop {
            end: Some(ts("12:30"))
        }]
    );
}

#[test]
fn starting_another_entry_closes_the_pending_prompt() {
    let mut i = idle_app(IdleSettings::default());
    away_and_back(&mut i);
    let id = open_kind(&mut i.app, WindowKind::Idle);
    let mut other = TimeEntry::started(ts("11:00"));
    other.project = Some("Docs".into());
    let effects = core_state(
        &mut i.app,
        AppState {
            running: Some(other),
            ..AppState::default()
        },
    );
    assert!(effects.contains(&Effect::CloseWindow(id)));
    assert!(i.app.idle_prompt.is_none());
    assert_eq!(commands(&mut i.rx), [], "nothing restarted");
}

#[test]
fn quitting_while_tracking_records_the_tick() {
    let mut i = idle_app(IdleSettings::default());
    let effects = i.app.update(Message::Quit);
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::RecordTick(file, _) if file.ends_with("idle-tick")))
    );
}

/// Idle settings with "Record idle time as break" on; breaks in use.
fn break_app(action: IdleAction) -> Idle {
    let mut i = idle_app(IdleSettings {
        record_as_break: true,
        ..actions(action)
    });
    i.app.update(Message::UseBreaks(true));
    commands(&mut i.rx);
    i
}

fn on_break() -> AppState {
    AppState {
        running: Some(tt_core::breaks::entry(
            tt_core::breaks::GENERIC,
            ts("10:12"),
            ts("10:20"),
        )),
        ..AppState::default()
    }
}

#[test]
fn pause_with_breaks_takes_and_ends_a_break() {
    let mut i = break_app(IdleAction::Pause);
    read(&mut i.app, "10:20", "10:12");
    assert_eq!(
        commands(&mut i.rx),
        [Command::TakeBreak {
            break_type: tt_core::breaks::GENERIC.into(),
            at: Some(ts("10:12"))
        }]
    );
    core_state(&mut i.app, on_break());
    assert_eq!(
        i.app.tray_status.as_ref().unwrap().icon,
        status::icon(Os::Linux, status::TrackState::Break, false),
        "the tray shows the break"
    );
    read(&mut i.app, "10:59", "10:59");
    assert_eq!(
        commands(&mut i.rx),
        [Command::EndBreak {
            at: Some(ts("10:59"))
        }]
    );
}

#[test]
fn ask_with_breaks_keep_idle_time_deletes_the_break() {
    let mut i = break_app(IdleAction::Ask);
    read(&mut i.app, "10:20", "10:12");
    commands(&mut i.rx);
    let lunch = on_break();
    let id = lunch.running.as_ref().unwrap().id;
    core_state(&mut i.app, lunch);
    let effects = read(&mut i.app, "10:59", "10:59");
    assert!(effects.contains(&Effect::OpenWindow(WindowKind::Idle)));
    i.app.answer_idle(tt_core::idle::Answer::KeepIdleTime);
    assert_eq!(
        commands(&mut i.rx),
        [Command::Change(Change::Delete(id)), copy(Some(ts("10:12")))]
    );
}

#[test]
fn lock_freezes_the_pomodoro_work_countdown_and_sleep_does_not() {
    let mut i = idle_app(IdleSettings::default());
    i.app.settings.pomodoro.enabled = true;
    i.app.pomodoro.start(ts("09:00"), &i.app.settings.pomodoro);
    i.app
        .update(Message::Session(SessionEvent::Lock, ts("09:10")));
    let phase = *i.app.pomodoro.phase().unwrap();
    assert_eq!(phase.frozen, Some(jiff::SignedDuration::from_mins(15)));
    assert_eq!(i.app.pomodoro.due(), None, "no phase timer while frozen");
    i.app
        .update(Message::Session(SessionEvent::Unlock, ts("09:40")));
    assert!(i.app.pomodoro.due().is_some(), "counts on after unlock");

    i.app.pomodoro.start(ts("09:00"), &i.app.settings.pomodoro);
    i.app
        .update(Message::Session(SessionEvent::Sleep, ts("09:10")));
    assert!(
        i.app.pomodoro.due().is_some(),
        "sleep follows the wall clock"
    );
}

#[test]
fn after_sleep_pomodoro_leaves_tracking_to_idle_handling() {
    let mut i = idle_app(IdleSettings::default());
    i.app.settings.pomodoro = tt_core::pomodoro::PomodoroSettings {
        enabled: true,
        break_behavior: tt_core::pomodoro::BreakBehavior::PauseTracking,
        ..Default::default()
    };
    i.app.pomodoro.start(ts("09:00"), &i.app.settings.pomodoro);
    commands(&mut i.rx);
    i.app
        .update(Message::Session(SessionEvent::Sleep, ts("09:20")));
    let effects = i
        .app
        .update(Message::Session(SessionEvent::Wake, ts("09:50")));
    assert!(effects.contains(&Effect::OpenWindow(WindowKind::Idle)));
    let sent = commands(&mut i.rx);
    // Pomodoro neither stops the entry at the 09:25 break nor copies it.
    assert!(
        !sent.contains(&Command::Stop {
            end: Some(ts("09:25"))
        }),
        "{sent:?}"
    );
    assert!(
        !sent.iter().any(|c| matches!(c, Command::Start { .. })),
        "{sent:?}"
    );
    assert!(i.app.pomodoro.phase().is_some(), "phases moved on");
}

#[test]
fn prompt_buttons_are_one_right_aligned_row() {
    let mut i = idle_app(IdleSettings::default());
    away_and_back(&mut i);
    let id = open_kind(&mut i.app, WindowKind::Idle);
    let right = super::window_right(WindowKind::Idle);
    let actions = [
        idle_prompt::RESUME,
        idle_prompt::KEEP,
        idle_prompt::ASSIGN,
        idle_prompt::STAY_STOPPED,
    ];
    super::dialog_row(&i.app, id, &actions, right);
    click(&mut i.app, id, idle_prompt::ASSIGN);
    super::dialog_row(&i.app, id, &[idle_prompt::CONFIRM], right);
}
