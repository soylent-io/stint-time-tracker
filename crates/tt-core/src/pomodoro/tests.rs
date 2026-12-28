use super::*;
use crate::store::tests::at;

fn s() -> PomodoroSettings {
    PomodoroSettings {
        enabled: true,
        ..PomodoroSettings::default()
    }
}

fn mins(m: i64) -> SignedDuration {
    SignedDuration::from_mins(m)
}

fn work() -> TimeEntry {
    let mut e = TimeEntry::started(at(10, 0));
    e.project = Some("Website".into());
    e.description = "spec".into();
    e
}

/// Runs phases to their ends from 10:00; the kinds and numbers seen.
fn kinds(p: &mut Pomodoro, s: &PomodoroSettings, phases: usize) -> Vec<(PhaseKind, u32)> {
    (0..phases)
        .map(|_| {
            let due = p.due().unwrap();
            let change = p.advance(due, s).unwrap();
            assert_eq!(change.ended, 1);
            (change.phase.kind, change.phase.number)
        })
        .collect()
}

#[test]
fn default_cycle_has_a_long_break_after_four_work_phases() {
    use PhaseKind::{LongBreak, ShortBreak, Work};
    let s = s();
    let mut p = Pomodoro::default();
    assert_eq!(p.phase(), None);
    p.start(at(10, 0), &s);
    assert_eq!(p.due(), Some(at(10, 25)));
    assert_eq!(p.advance(at(10, 24), &s), None, "not due yet");
    assert_eq!(
        kinds(&mut p, &s, 9),
        [
            (ShortBreak, 1),
            (Work, 2),
            (ShortBreak, 2),
            (Work, 3),
            (ShortBreak, 3),
            (Work, 4),
            (LongBreak, 4),
            (Work, 1),
            (ShortBreak, 1),
        ]
    );
}

#[test]
fn durations_and_interval_are_configurable_and_clamped() {
    let s = PomodoroSettings {
        work_minutes: 50,
        short_break_minutes: 10,
        long_break_minutes: 0,
        long_break_every: 2,
        ..s()
    };
    let mut p = Pomodoro::default();
    p.start(at(9, 0), &s);
    assert_eq!(p.due(), Some(at(9, 50)));
    let c = p.advance(at(9, 50), &s).unwrap();
    assert_eq!(
        (c.phase.kind, c.phase.ends_at),
        (PhaseKind::ShortBreak, at(10, 0))
    );
    p.advance(at(10, 0), &s).unwrap();
    let c = p.advance(at(10, 50), &s).unwrap();
    // Long break of 0 minutes is clamped to 1.
    assert_eq!(
        (c.phase.kind, c.phase.ends_at),
        (PhaseKind::LongBreak, at(10, 51))
    );
}

#[test]
fn notice_names_the_next_phase_and_its_length() {
    let s = s();
    let mut p = Pomodoro::default();
    p.start(at(10, 0), &s);
    let c = p.advance(at(10, 25), &s).unwrap();
    assert_eq!(
        notice(&c, &s),
        Notice {
            title: "Break — 5 min".into(),
            body: "Work 1/4 done.".into()
        }
    );
    let c = p.advance(at(10, 30), &s).unwrap();
    assert_eq!(notice(&c, &s).title, "Work — 25 min");
    assert_eq!(c.phase.label(4), "Work 2/4");
}

#[test]
fn skip_and_stop() {
    let s = s();
    let mut p = Pomodoro::default();
    p.start(at(10, 0), &s);
    let c = p.skip(at(10, 10), &s).unwrap();
    assert_eq!(
        (c.phase.kind, c.phase.ends_at),
        (PhaseKind::ShortBreak, at(10, 15))
    );
    assert_eq!(c.track, [Track::BreakStarts(at(10, 10))]);
    // Skipping the break starts the next work phase at once.
    let c = p.skip(at(10, 12), &s).unwrap();
    assert_eq!((c.phase.kind, c.phase.number), (PhaseKind::Work, 2));
    assert_eq!(c.phase.ends_at, at(10, 37));
    assert_eq!(c.track, [Track::WorkResumes]);
    p.stop();
    assert_eq!(p.phase(), None);
    assert_eq!(p.skip(at(10, 13), &s), None);
}

#[test]
fn idle_freezes_the_work_countdown() {
    let s = s();
    let mut p = Pomodoro::default();
    p.start(at(10, 0), &s);
    // 10 minutes left at 10:15; away until 10:35.
    p.freeze(at(10, 15), &s);
    assert!(p.phase().unwrap().frozen.is_some());
    assert_eq!(p.due(), None);
    assert_eq!(p.advance(at(10, 35), &s), None);
    assert_eq!(p.phase().unwrap().remaining(at(10, 35)), mins(10));
    p.resume(at(10, 35));
    assert_eq!(p.due(), Some(at(10, 45)));
    // Idle during a break does not freeze it.
    p.advance(at(10, 45), &s).unwrap();
    p.freeze(at(10, 46), &s);
    assert_eq!(p.phase().unwrap().frozen, None);
    assert_eq!(p.due(), Some(at(10, 50)));
}

#[test]
fn sleep_through_two_phase_ends_advances_once() {
    let s = s();
    let mut p = Pomodoro::default();
    p.start(at(10, 0), &s);
    // Asleep 10:20–10:50: work ends 10:25, break ends 10:30, work 2 runs.
    let c = p.advance(at(10, 50), &s).unwrap();
    assert_eq!(c.ended, 2);
    assert_eq!((c.phase.kind, c.phase.number), (PhaseKind::Work, 2));
    assert_eq!(c.phase.ends_at, at(10, 55));
    assert_eq!(
        c.track,
        [Track::BreakStarts(at(10, 25)), Track::WorkResumes]
    );
    assert_eq!(notice(&c, &s).body, "2 phases ended while you were away.");
}

#[test]
fn pause_tracking_stops_and_starts_a_copy() {
    let s = s();
    let mut p = Pomodoro::default();
    p.start(at(10, 0), &s);
    let entry = work();
    let c = p.advance(at(10, 25), &s).unwrap();
    assert_eq!(
        p.commands(&c, BreakBehavior::PauseTracking, Some(&entry), None),
        [Command::Stop {
            end: Some(at(10, 25))
        }]
    );
    let c = p.advance(at(10, 30), &s).unwrap();
    assert_eq!(
        p.commands(&c, BreakBehavior::PauseTracking, None, None),
        [Command::Start {
            request: StartRequest::again(&entry),
            mode: None
        }]
    );
    // Something started during the break wins.
    let c = p.advance(at(10, 55), &s).unwrap();
    p.commands(&c, BreakBehavior::PauseTracking, Some(&entry), None);
    let c = p.advance(at(11, 0), &s).unwrap();
    let other = TimeEntry::started(at(10, 57));
    assert_eq!(
        p.commands(&c, BreakBehavior::PauseTracking, Some(&other), None),
        []
    );
}

#[test]
fn keep_tracking_sends_nothing() {
    let s = s();
    let mut p = Pomodoro::default();
    p.start(at(10, 0), &s);
    let c = p.advance(at(10, 25), &s).unwrap();
    assert_eq!(
        p.commands(
            &c,
            BreakBehavior::KeepTracking,
            Some(&work()),
            Some("Break")
        ),
        []
    );
}

#[test]
fn record_as_break_takes_and_ends_a_break() {
    let s = s();
    let mut p = Pomodoro::default();
    p.start(at(10, 0), &s);
    let c = p.advance(at(10, 25), &s).unwrap();
    assert_eq!(
        p.commands(
            &c,
            BreakBehavior::RecordAsBreak,
            Some(&work()),
            Some("Coffee")
        ),
        [Command::TakeBreak {
            break_type: "Coffee".into(),
            at: Some(at(10, 25))
        }]
    );
    let on_break = crate::breaks::entry("Coffee", at(10, 25), at(10, 25));
    let c = p.advance(at(10, 30), &s).unwrap();
    assert_eq!(
        p.commands(
            &c,
            BreakBehavior::RecordAsBreak,
            Some(&on_break),
            Some("Coffee")
        ),
        [Command::EndBreak { at: None }]
    );
    // Without breaks in use: tracking is kept.
    let c = p.advance(at(10, 55), &s).unwrap();
    assert_eq!(
        p.commands(&c, BreakBehavior::RecordAsBreak, Some(&work()), None),
        []
    );
    // Across a whole break after sleep: take and end.
    let mut p = Pomodoro::default();
    p.start(at(10, 0), &s);
    let c = p.advance(at(10, 50), &s).unwrap();
    assert_eq!(
        p.commands(
            &c,
            BreakBehavior::RecordAsBreak,
            Some(&work()),
            Some("Coffee")
        ),
        [
            Command::TakeBreak {
                break_type: "Coffee".into(),
                at: Some(at(10, 25))
            },
            Command::EndBreak { at: None }
        ]
    );
}

#[test]
fn nothing_running_at_the_break_sends_nothing() {
    let s = s();
    let mut p = Pomodoro::default();
    p.start(at(10, 0), &s);
    let c = p.advance(at(10, 25), &s).unwrap();
    for behavior in BreakBehavior::ALL {
        assert_eq!(p.commands(&c, behavior, None, Some("Break")), []);
    }
}

#[test]
fn only_the_break_it_took_is_ended_whatever_the_settings_now() {
    let s = s();
    let mut p = Pomodoro::default();
    p.start(at(10, 0), &s);
    let c = p.advance(at(10, 25), &s).unwrap();
    p.commands(
        &c,
        BreakBehavior::RecordAsBreak,
        Some(&work()),
        Some("Coffee"),
    );
    // "Use breaks" turned off during the break: it still ends.
    let ours = crate::breaks::entry("Coffee", at(10, 25), at(10, 25));
    let c = p.advance(at(10, 30), &s).unwrap();
    assert_eq!(
        p.commands(&c, BreakBehavior::KeepTracking, Some(&ours), None),
        [Command::EndBreak { at: None }]
    );
    // A break the user took during work is theirs: it keeps running.
    let lunch = crate::breaks::entry("Lunch", at(10, 40), at(10, 40));
    let c = p.advance(at(10, 55), &s).unwrap();
    assert_eq!(
        p.commands(
            &c,
            BreakBehavior::RecordAsBreak,
            Some(&lunch),
            Some("Coffee")
        ),
        []
    );
    let c = p.advance(at(11, 0), &s).unwrap();
    assert_eq!(
        p.commands(
            &c,
            BreakBehavior::RecordAsBreak,
            Some(&lunch),
            Some("Coffee")
        ),
        []
    );
}

#[test]
fn idle_from_before_the_phase_freezes_its_whole_length() {
    let s = s();
    let mut p = Pomodoro::default();
    p.start(at(10, 0), &s);
    p.freeze(at(9, 55), &s);
    assert_eq!(p.phase().unwrap().remaining(at(10, 5)), mins(25));
}

#[test]
fn a_shorter_interval_mid_cycle_takes_the_long_break_next() {
    let mut s = s();
    let mut p = Pomodoro::default();
    p.start(at(10, 0), &s);
    kinds(&mut p, &s, 6);
    assert_eq!(p.phase().unwrap().number, 4);
    s.long_break_every = 3;
    assert_eq!(p.phase().unwrap().label(3), "Work 3/3");
    assert_eq!(
        kinds(&mut p, &s, 2),
        [(PhaseKind::LongBreak, 4), (PhaseKind::Work, 1)]
    );
}

#[test]
fn upcoming_lists_the_next_phase_ends_with_their_notices() {
    let s = s();
    let mut p = Pomodoro::default();
    assert_eq!(p.upcoming(at(10, 0), &s), [], "off");
    p.start(at(10, 0), &s);
    let list = |p: &Pomodoro, after| -> Vec<(Timestamp, String)> {
        p.upcoming(after, &s)
            .into_iter()
            .map(|(due, n)| (due, format!("{}: {}", n.title, n.body)))
            .collect()
    };
    let all = [
        (at(10, 25), "Break — 5 min: Work 1/4 done."),
        (at(10, 30), "Work — 25 min: The break is over."),
        (at(10, 55), "Break — 5 min: Work 2/4 done."),
        (at(11, 0), "Work — 25 min: The break is over."),
        (at(11, 25), "Break — 5 min: Work 3/4 done."),
        (at(11, 30), "Work — 25 min: The break is over."),
        (at(11, 55), "Long break — 15 min: Work 4/4 done."),
        (at(12, 10), "Work — 25 min: The break is over."),
    ]
    .map(|(due, text)| (due, text.to_owned()));
    assert_eq!(list(&p, at(10, 0)), all);
    // From a break on; what is over is left out.
    p.advance(at(10, 25), &s);
    assert_eq!(list(&p, at(10, 26))[..7], all[1..]);
    assert_eq!(list(&p, at(10, 26)).len(), UPCOMING);
    assert_eq!(list(&p, at(11, 0))[0], all[4]);
    assert_eq!(p.due(), Some(at(10, 30)), "the cycle itself stays");
}
