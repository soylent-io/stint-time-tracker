//! Idle detection: OS readings into the machine, commands, prompt, tray.

use std::time::Duration;

use jiff::Timestamp;
use tt_core::idle::{AtEvent, AwayAction, IdleSettings, Trigger};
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

const ASK: AwayAction = AwayAction::ASK;
const CONTINUE: AwayAction = AwayAction::CONTINUE;
const STOP: AwayAction = AwayAction::STOP;

/// Idle (inactivity) set to `i`, the rest default.
fn actions(i: AwayAction) -> IdleSettings {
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
fn continue_stops_shows_paused_and_resumes_with_a_copy() {
    let mut i = idle_app(actions(CONTINUE));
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
    let mut i = idle_app(actions(ASK));
    let effects = away_and_back(&mut i);
    assert!(effects.contains(&Effect::OpenWindow(WindowKind::Idle)));
    assert!(effects.iter().any(
        |e| matches!(e, Effect::Notify { title, .. } if title.starts_with("You were away 00:47"))
    ));
    let id = open_kind(&mut i.app, WindowKind::Idle);
    assert!(find(&i.app, id, "Stopped at 10:12: Website"));
    let effects = click(&mut i.app, id, idle_prompt::RESUME);
    assert!(effects.contains(&Effect::CloseWindow(id)), "prompt closes");
    assert_eq!(commands(&mut i.rx), [copy(None)]);

    // Keep idle time: from idle start, no gap.
    let mut i = idle_app(actions(ASK));
    away_and_back(&mut i);
    let id = open_kind(&mut i.app, WindowKind::Idle);
    click(&mut i.app, id, idle_prompt::KEEP);
    assert_eq!(commands(&mut i.rx), [copy(Some(ts("10:12")))]);

    // Stay stopped.
    let mut i = idle_app(actions(ASK));
    away_and_back(&mut i);
    let id = open_kind(&mut i.app, WindowKind::Idle);
    click(&mut i.app, id, idle_prompt::STAY_STOPPED);
    assert_eq!(commands(&mut i.rx), []);
    assert!(i.app.idle_prompt.is_none());
}

#[test]
fn ask_assign_creates_the_idle_entry_then_resumes() {
    for then_resume in [true, false] {
        let mut i = idle_app(actions(ASK));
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

/// The update is installed while the user is away.
#[test]
fn update_restarts_only_after_the_return() {
    use tt_platform::update::{AfterQuit, Installed};
    let after_quit = AfterQuit {
        program: "new".into(),
        args: vec![],
    };
    let installed = || Message::UpdateInstalled(Ok(Installed::Quit(after_quit.clone())));
    let restarts = |effects: &[Effect]| {
        effects.contains(&Effect::StartQuitTimer)
            && effects.iter().any(|e| matches!(e, Effect::RecordTick(..)))
    };

    let mut i = idle_app(actions(CONTINUE));
    read(&mut i.app, "10:20", "10:12");
    commands(&mut i.rx);
    core_state(&mut i.app, AppState::default());
    assert_eq!(i.app.update(installed()), []);
    assert!(restarts(&read(&mut i.app, "10:59", "10:59")));
    assert_eq!(
        commands(&mut i.rx),
        [copy(Some(ts("10:59"))), Command::Quit],
        "the entry is back first"
    );

    let mut i = idle_app(actions(ASK));
    away_and_back(&mut i);
    let id = open_kind(&mut i.app, WindowKind::Idle);
    assert_eq!(i.app.update(installed()), []);
    assert!(restarts(&click(&mut i.app, id, idle_prompt::RESUME)));
    assert_eq!(commands(&mut i.rx), [copy(None), Command::Quit]);

    // The user quits instead: no restart.
    let mut i = idle_app(actions(ASK));
    away_and_back(&mut i);
    i.app.update(installed());
    i.app.update(Message::Quit);
    assert_eq!(
        i.app.update(Message::Core(worker::Event::Stopped)),
        [Effect::Exit]
    );
}

#[test]
fn closing_the_prompt_leaves_the_entry_ended() {
    let mut i = idle_app(actions(ASK));
    away_and_back(&mut i);
    let id = open_kind(&mut i.app, WindowKind::Idle);
    i.app.update(Message::CloseRequested(id));
    assert!(i.app.idle_prompt.is_none());
    assert_eq!(commands(&mut i.rx), []);
    assert_eq!(i.app.window_state(WindowKind::Idle), WindowState::Closed);
}

#[test]
fn idle_nothing_by_default_keeps_the_entry_running() {
    let mut i = idle_app(IdleSettings::default());
    read(&mut i.app, "11:20", "10:12");
    read(&mut i.app, "11:21", "11:21");
    assert_eq!(commands(&mut i.rx), [], "the entry keeps running");
    assert!(i.app.idle_prompt.is_none());
}

#[test]
fn stop_without_a_return_stays_stopped() {
    let mut i = idle_app(actions(STOP));
    let effects = away_and_back(&mut i);
    assert!(!effects.contains(&Effect::OpenWindow(WindowKind::Idle)));
    assert_eq!(commands(&mut i.rx), [], "nothing starts on return");
}

#[test]
fn sleep_stops_at_the_sleep_time() {
    let mut i = idle_app(IdleSettings {
        sleep: STOP,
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
    let mut i = idle_app(actions(ASK));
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
    let mut i = idle_app(actions(ASK));
    i.app.update(Message::OpenSettings);
    let id = open_kind(&mut i.app, WindowKind::Settings);
    assert!(!find(&i.app, id, ui::settings::IDLE_UNAVAILABLE));
    let lock_nothing = AwayAction::IGNORE;
    i.app
        .update(Message::AwayAction(Trigger::Lock, lock_nothing));
    i.app
        .update(Message::AwayAction(Trigger::Inactivity, CONTINUE));
    i.app.update(Message::IdleThreshold(15));
    let saved: Vec<_> = commands(&mut i.rx)
        .into_iter()
        .filter_map(|c| match c {
            Command::SaveSettings(s) => Some(s.idle),
            _ => None,
        })
        .collect();
    assert_eq!(saved.last().unwrap().lock, lock_nothing);
    assert_eq!(saved.last().unwrap().inactivity, CONTINUE);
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
    let mut i = idle_app(actions(ASK));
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
    let mut i = idle_app(actions(ASK));
    let effects = i.app.update(Message::Quit);
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::RecordTick(file, _) if file.ends_with("idle-tick")))
    );
}

/// Idle settings with "Record idle time as break" on; breaks in use.
fn break_app(action: AwayAction) -> Idle {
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
fn continue_with_breaks_takes_and_ends_a_break() {
    let mut i = break_app(CONTINUE);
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
    let mut i = break_app(ASK);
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
    let mut i = idle_app(actions(ASK));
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
fn ignored_idle_still_freezes_the_pomodoro_work_countdown() {
    // Idle is Nothing by default: the entry runs on, the countdown waits.
    let mut i = idle_app(IdleSettings::default());
    i.app.settings.pomodoro.enabled = true;
    i.app.pomodoro.start(ts("09:00"), &i.app.settings.pomodoro);
    read(&mut i.app, "09:20", "09:10");
    assert_eq!(commands(&mut i.rx), [], "the entry keeps running");
    let phase = *i.app.pomodoro.phase().unwrap();
    assert_eq!(phase.frozen, Some(jiff::SignedDuration::from_mins(15)));
    read(&mut i.app, "09:40", "09:40");
    assert!(i.app.pomodoro.due().is_some(), "counts on after the return");
}

#[test]
fn after_sleep_pomodoro_leaves_tracking_to_idle_handling() {
    let mut i = idle_app(actions(ASK));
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
    let mut i = idle_app(actions(ASK));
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
    // In the window grown for the selectors.
    let mut ui = iced_test::Simulator::with_size(
        crate::ui::style::iced_settings(),
        ui::idle_prompt::size(true),
        i.app.view(id),
    );
    let confirm = ui.find(idle_prompt::CONFIRM).unwrap().bounds();
    ui::style::tests::assert_dialog_row(&[idle_prompt::CONFIRM], &[confirm], right);
}

/// The Settings window at `size` with these idle settings.
fn settings_at(idle: IdleSettings) -> (App, window::Id, tempfile::TempDir) {
    let (mut app, dir) = app();
    let _rx = with_core(&mut app);
    app.settings.onboarding_done = true;
    app.settings.idle = idle;
    let id = open_kind(&mut app, WindowKind::Settings);
    (app, id, dir)
}

#[test]
fn away_rows_fit_the_smallest_settings_window() {
    let mut idle = IdleSettings {
        threshold_minutes: 120,
        ..IdleSettings::default()
    };
    idle.inactivity.at_event = AtEvent::Stop;
    let (app, id, _dir) = settings_at(idle);
    // Wide enough that the section takes its natural width.
    let mut ui = iced_test::Simulator::with_size(
        crate::ui::style::iced_settings(),
        iced::Size::new(2000.0, 2000.0),
        app.view(id),
    );
    let natural = ui
        .find(iced::widget::Id::new(ui::settings::AWAY_ID))
        .unwrap()
        .bounds()
        .width;
    let min = window_settings(WindowKind::Settings).min_size.unwrap();
    let room = min.width - 2.0 * ui::style::STYLE.padding;
    // Fits, with a pixel and rounding to spare.
    assert!(
        natural <= room - 1.0 && natural > room - 2.0,
        "{natural} in {room} (smallest width {})",
        min.width
    );
}

#[test]
fn threshold_beyond_the_range_shows_as_applied() {
    // Wider than the "120 min" the smallest width allows for, if shown.
    let (app, id, _dir) = settings_at(IdleSettings {
        threshold_minutes: 88_888,
        ..IdleSettings::default()
    });
    let mut ui = iced_test::Simulator::with_size(
        crate::ui::style::iced_settings(),
        iced::Size::new(2000.0, 2000.0),
        app.view(id),
    );
    let natural = ui
        .find(iced::widget::Id::new(ui::settings::AWAY_ID))
        .unwrap()
        .bounds()
        .width;
    let min = window_settings(WindowKind::Settings).min_size.unwrap();
    assert!(
        natural <= min.width - 2.0 * ui::style::STYLE.padding,
        "{natural}"
    );
}

#[test]
fn on_return_is_disabled_while_the_event_is_ignored() {
    let style = ui::style::STYLE;
    // Idle is ignored by default; the click lands on its On return.
    let click_on_return = |idle: IdleSettings| {
        let (app, id, _dir) = settings_at(idle);
        let size = window_settings(WindowKind::Settings).size;
        let mut ui =
            iced_test::Simulator::with_size(crate::ui::style::iced_settings(), size, app.view(id));
        let label = ui.find("Idle").unwrap().bounds();
        let on_return = ui.find(ui::settings::ON_RETURN).unwrap().bounds();
        assert!(
            (on_return.center_y() - label.center_y()).abs() < 1.0 && on_return.x > label.x,
            "on the Idle line"
        );
        let at = iced::Point::new(
            on_return.x + on_return.width + style.spacing + 20.0,
            on_return.center_y(),
        );
        ui.point_at(at);
        let _ = ui.simulate(iced_test::simulator::click());
        // A row of the list, if one opened under the selector.
        let row = ui::style::menu_height(3, style.text_size) / 3.0;
        ui.point_at(iced::Point::new(at.x, on_return.center_y() + 2.0 * row));
        let _ = ui.simulate(iced_test::simulator::click());
        ui.into_messages().collect::<Vec<_>>()
    };
    assert!(
        click_on_return(IdleSettings::default()).is_empty(),
        "disabled: nothing sent"
    );
    let mut idle = IdleSettings::default();
    idle.inactivity.at_event = AtEvent::Stop;
    let sent = click_on_return(idle);
    assert!(
        matches!(
            &sent[..],
            [Message::AwayAction(Trigger::Inactivity, a)] if a.at_event == AtEvent::Stop
        ),
        "enabled with Stop: {sent:?}"
    );
}

#[test]
fn prompt_fits_its_content_and_grows_for_assign() {
    let mut i = idle_app(actions(ASK));
    away_and_back(&mut i);
    let id = open_kind(&mut i.app, WindowKind::Idle);
    let style = ui::style::STYLE;
    let pad = ui::style::DIALOG_BUTTON_PADDING;
    let fits = |app: &App, size: iced::Size, last: &str, first: &str| {
        let mut ui =
            iced_test::Simulator::with_size(crate::ui::style::iced_settings(), size, app.view(id));
        let last = ui.find(last).unwrap().bounds();
        let below = size.height - (last.y + last.height + pad.bottom);
        assert!(
            (below - style.padding).abs() < 1.0,
            "{last:?}: one margin below, got {below}"
        );
        let first = ui.find(first).unwrap().bounds();
        assert!(
            first.x - pad.left >= style.padding - 0.5,
            "{first:?} inside"
        );
    };
    let window = window_settings(WindowKind::Idle);
    assert!(!window.resizable);
    assert_eq!(window.size, ui::idle_prompt::size(false));
    fits(
        &i.app,
        window.size,
        idle_prompt::RESUME,
        idle_prompt::RESUME,
    );

    let effects = click(&mut i.app, id, idle_prompt::ASSIGN);
    let grown = ui::idle_prompt::size(true);
    assert_eq!(effects, [Effect::ResizeWindow(id, grown)]);
    fits(&i.app, grown, idle_prompt::CONFIRM, idle_prompt::RESUME);
    // Once grown, it stays.
    assert_eq!(
        i.app
            .update(Message::IdlePrompt(PromptMsg::Description("x".into()))),
        []
    );
}
