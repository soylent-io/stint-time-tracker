#![allow(clippy::many_single_char_names)] // s, e, c, m, t: settings, entry, context, machine, time

use std::sync::LazyLock;

use super::*;

fn t(hm: &str) -> Timestamp {
    format!("2026-11-02T{hm}:00Z").parse().unwrap()
}

fn mins(m: u64) -> Duration {
    Duration::from_secs(m * 60)
}

static ENTRY: LazyLock<TimeEntry> = LazyLock::new(|| {
    let mut e = TimeEntry::started(t("09:00"));
    e.client = Some("Acme".into());
    e.project = Some("Website".into());
    e.description = "Landing page".into();
    e
});

fn entry() -> TimeEntry {
    ENTRY.clone()
}

const ASK: AwayAction = AwayAction::ASK;
const CONTINUE: AwayAction = AwayAction::CONTINUE;
const STOP: AwayAction = AwayAction::STOP;
const IGNORE: AwayAction = AwayAction::IGNORE;

fn settings(inactivity: AwayAction, sleep: AwayAction, lock: AwayAction) -> IdleSettings {
    IdleSettings {
        threshold_minutes: 5,
        inactivity,
        sleep,
        lock,
        record_as_break: false,
    }
}

fn ctx<'a>(running: Option<&'a TimeEntry>, settings: &'a IdleSettings) -> Context<'a> {
    Context {
        running,
        settings,
        backdated_start: true,
        idle_break: None,
    }
}

fn break_ctx<'a>(running: Option<&'a TimeEntry>, settings: &'a IdleSettings) -> Context<'a> {
    Context {
        idle_break: Some("Break"),
        ..ctx(running, settings)
    }
}

fn idle_break(from: &str) -> TimeEntry {
    crate::breaks::entry("Break", t(from), t(from))
}

fn copy_at(start: Option<Timestamp>) -> Output {
    Output::Start(StartRequest {
        start,
        ..StartRequest::again(&entry())
    })
}

/// Polls every 30 s from `from` (inclusive) to `to` with the last input at `input`.
fn poll_until(
    m: &mut Machine,
    from: Timestamp,
    to: Timestamp,
    input: Timestamp,
    ctx: &Context<'_>,
) -> Vec<(Timestamp, Vec<Output>)> {
    let mut out = Vec::new();
    let mut now = from;
    while now <= to {
        let idle = if now > input {
            now.duration_since(input).unsigned_abs()
        } else {
            Duration::ZERO
        };
        let o = m.poll(now, idle, ctx);
        if !o.is_empty() {
            out.push((now, o));
        }
        now += SignedDuration::from_secs(30);
    }
    out
}

#[test]
fn defaults_idle_nothing_lock_and_sleep_stop_and_ask() {
    let s = IdleSettings::default();
    assert_eq!(s.threshold(), SignedDuration::from_mins(5));
    assert_eq!(
        s.inactivity, IGNORE,
        "Idle: Nothing, On return preset to Ask"
    );
    assert!(!s.inactivity.stops());
    assert_eq!(s.lock, ASK);
    assert_eq!(s.sleep, ASK);
    let out_of_range = IdleSettings {
        threshold_minutes: 0,
        ..s
    };
    assert_eq!(out_of_range.threshold(), SignedDuration::from_mins(1));
}

#[test]
fn settings_round_trip_in_the_new_form() {
    let s = settings(
        CONTINUE,
        STOP,
        AwayAction::new(AtEvent::Nothing, OnReturn::Continue),
    );
    let text = toml::to_string(&s).unwrap();
    assert!(
        text.contains("[inactivity]\nat_event = \"stop\"\non_return = \"continue\""),
        "{text}"
    );
    assert_eq!(toml::from_str::<IdleSettings>(&text).unwrap(), s);
}

#[test]
fn earlier_actions_are_converted() {
    for (old, new) in [
        ("pause", CONTINUE),
        ("stop", STOP),
        ("notify", IGNORE),
        ("none", IGNORE),
    ] {
        let text = format!("inactivity = \"{old}\"\nsleep = \"{old}\"\nlock = \"{old}\"\n");
        let s: IdleSettings = toml::from_str(&text).unwrap();
        for trigger in [Trigger::Inactivity, Trigger::Sleep, Trigger::Lock] {
            assert_eq!(s.action(trigger), new, "{old} for {trigger:?}");
        }
    }
}

#[test]
fn earlier_ask_becomes_each_triggers_new_default() {
    // Ask was the old default everywhere; Idle now defaults to Nothing.
    let s: IdleSettings =
        toml::from_str("inactivity = \"ask\"\nsleep = \"ask\"\nlock = \"ask\"\n").unwrap();
    assert_eq!(s.inactivity, IGNORE);
    assert_eq!(s.sleep, ASK);
    assert_eq!(s.lock, ASK);
}

#[test]
fn unreadable_values_take_each_triggers_default() {
    let s: IdleSettings =
        toml::from_str("inactivity = \"later\"\nsleep = 3\nlock = \"maybe\"\n").unwrap();
    assert_eq!(s, IdleSettings::default());
    // Key by key in the new form.
    let s: IdleSettings = toml::from_str(
        "[inactivity]\nat_event = \"stop\"\non_return = \"later\"\n\
         [lock]\non_return = \"continue\"\n\
         [sleep]\nat_event = 1\non_return = \"nothing\"\n",
    )
    .unwrap();
    assert_eq!(s.inactivity, ASK);
    assert_eq!(s.lock, CONTINUE);
    assert_eq!(s.sleep, STOP);
    assert_eq!(s.threshold_minutes, 5);
}

#[test]
fn idle_start_is_back_dated_to_last_input() {
    let s = settings(STOP, ASK, ASK);
    let e = entry();
    let c = ctx(Some(&e), &s);
    let mut m = Machine::default();
    // Last input at 10:12; polls every 30 s from 10:00.
    let out = poll_until(&mut m, t("10:00"), t("10:20"), t("10:12"), &c);
    assert_eq!(out.len(), 1, "{out:?}");
    let (at, o) = &out[0];
    assert!(*at >= t("10:17") && *at <= t("10:17") + SignedDuration::from_secs(30));
    assert_eq!(o, &[Output::StopAt(t("10:12"))]);
}

#[test]
fn stop_ends_at_idle_start_and_starts_nothing() {
    let s = settings(STOP, ASK, ASK);
    let e = entry();
    let mut m = Machine::default();
    assert_eq!(
        m.poll(t("10:20"), mins(8), &ctx(Some(&e), &s)),
        [Output::StopAt(t("10:12"))]
    );
    // Back with nothing running: no action.
    assert_eq!(m.poll(t("10:59"), Duration::ZERO, &ctx(None, &s)), []);
    assert_eq!(m.paused(), None);
}

#[test]
fn continue_and_resume() {
    let s = settings(CONTINUE, ASK, ASK);
    let e = entry();
    let mut m = Machine::default();
    assert_eq!(
        m.poll(t("10:20"), mins(8), &ctx(Some(&e), &s)),
        [Output::StopAt(t("10:12"))]
    );
    assert_eq!(m.paused().unwrap().1, t("10:12"), "tray shows paused");
    assert_eq!(m.poll_interval(&ctx(None, &s), t("10:20")), Some(POLL_AWAY));
    // Away for long: back to the slow interval.
    assert_eq!(
        m.poll_interval(&ctx(None, &s), t("10:12") + AWAY_BACKOFF),
        Some(POLL_ACTIVE)
    );
    // Still away.
    assert_eq!(m.poll(t("10:40"), mins(28), &ctx(None, &s)), []);
    // Input at 10:59.
    assert_eq!(
        m.poll(
            t("10:59") + SignedDuration::from_secs(4),
            Duration::from_secs(4),
            &ctx(None, &s)
        ),
        [copy_at(Some(t("10:59")))]
    );
    assert_eq!(m.paused(), None);

    // Without backdated starts, the copy starts now.
    let mut m = Machine::default();
    m.poll(t("10:20"), mins(8), &ctx(Some(&e), &s));
    let no_backdate = Context {
        backdated_start: false,
        ..ctx(None, &s)
    };
    assert_eq!(
        m.poll(t("10:59"), Duration::ZERO, &no_backdate),
        [copy_at(None)]
    );
}

#[test]
fn continue_does_not_start_over_another_running_entry() {
    let s = settings(CONTINUE, ASK, ASK);
    let e = entry();
    let mut m = Machine::default();
    m.poll(t("10:20"), mins(8), &ctx(Some(&e), &s));
    let other = TimeEntry::started(t("10:50"));
    assert_eq!(
        m.poll(t("10:59"), Duration::ZERO, &ctx(Some(&other), &s)),
        []
    );
}

fn asked(s: IdleSettings) -> Machine {
    let e = entry();
    let mut m = Machine::default();
    assert_eq!(
        m.poll(t("10:20"), mins(8), &ctx(Some(&e), &s)),
        [Output::StopAt(t("10:12"))]
    );
    let out = m.poll(t("10:59"), Duration::ZERO, &ctx(None, &s));
    assert_eq!(
        out,
        [Output::ShowPrompt(Period {
            since: t("10:12"),
            until: t("10:59"),
            entry: entry(),
        })]
    );
    assert!(m.awaiting().is_some());
    out.into_iter().for_each(drop);
    m
}

#[test]
fn ask_resume_starts_a_copy_now() {
    let s = settings(ASK, ASK, ASK);
    let mut m = asked(s);
    assert_eq!(
        m.answer(Answer::Resume, t("11:00"), &ctx(None, &s)),
        [copy_at(None)]
    );
    assert!(m.awaiting().is_none());
}

#[test]
fn ask_keep_idle_time_continues_without_a_gap() {
    let s = settings(ASK, ASK, ASK);
    let mut m = asked(s);
    assert_eq!(
        m.answer(Answer::KeepIdleTime, t("11:00"), &ctx(None, &s)),
        [copy_at(Some(t("10:12")))]
    );

    // Provider without backdated starts: the idle time as its own entry
    // up to the answer, then a copy from now.
    let mut m = asked(s);
    let no_backdate = Context {
        backdated_start: false,
        ..ctx(None, &s)
    };
    let out = m.answer(Answer::KeepIdleTime, t("11:00"), &no_backdate);
    let [Output::Create(gap), start] = out.as_slice() else {
        panic!("{out:?}")
    };
    assert_eq!((gap.start, gap.end), (t("10:12"), Some(t("11:00"))));
    assert_eq!(gap.project.as_deref(), Some("Website"));
    assert_eq!(gap.description, "Landing page");
    assert_eq!(start, &copy_at(None));
}

#[test]
fn ask_assign_with_and_without_resuming() {
    let s = settings(ASK, ASK, ASK);
    let names = StartRequest {
        project: Some("Meetings".into()),
        description: "Client call".into(),
        ..StartRequest::default()
    };
    for then_resume in [true, false] {
        let mut m = asked(s);
        let out = m.answer(
            Answer::Assign {
                names: names.clone(),
                then_resume,
            },
            t("11:00"),
            &ctx(None, &s),
        );
        let Output::Create(meeting) = &out[0] else {
            panic!("{out:?}")
        };
        assert_eq!((meeting.start, meeting.end), (t("10:12"), Some(t("10:59"))));
        assert_eq!(meeting.project.as_deref(), Some("Meetings"));
        assert_eq!(meeting.client, None);
        assert_eq!(meeting.description, "Client call");
        if then_resume {
            assert_eq!(out[1..], [copy_at(None)]);
        } else {
            assert_eq!(out.len(), 1, "nothing running");
        }
    }
}

#[test]
fn ask_stay_stopped_and_answers_without_a_prompt_are_ignored() {
    let s = settings(ASK, ASK, ASK);
    let mut m = asked(s);
    assert_eq!(
        m.answer(Answer::StayStopped, t("11:00"), &ctx(None, &s)),
        []
    );
    assert_eq!(m.answer(Answer::Resume, t("11:01"), &ctx(None, &s)), []);
}

#[test]
fn ask_never_answered_keeps_the_entry_ended_overnight() {
    let s = settings(ASK, ASK, ASK);
    let e = entry();
    let mut m = Machine::default();
    let evening: Timestamp = "2026-11-02T18:12:00Z".parse().unwrap();
    assert_eq!(
        m.poll(evening, mins(7), &ctx(Some(&e), &s)),
        [Output::StopAt("2026-11-02T18:05:00Z".parse().unwrap())]
    );
    // Overnight polls while away change nothing.
    let night: Timestamp = "2026-11-03T03:00:00Z".parse().unwrap();
    assert_eq!(
        m.poll(
            night,
            night
                .duration_since("2026-11-02T18:05:00Z".parse().unwrap())
                .unsigned_abs(),
            &ctx(None, &s)
        ),
        []
    );
    let morning: Timestamp = "2026-11-03T08:30:00Z".parse().unwrap();
    let out = m.poll(morning, Duration::ZERO, &ctx(None, &s));
    assert!(
        matches!(&out[..], [Output::ShowPrompt(p)] if p.since == "2026-11-02T18:05:00Z".parse::<Timestamp>().unwrap())
    );
}

/// Every combination at the event and on return, for each trigger.
#[test]
fn each_combination_on_a_running_entry() {
    let e = entry();
    for at_event in AtEvent::ALL {
        for on_return in OnReturn::ALL {
            let a = AwayAction::new(at_event, on_return);
            for trigger in [Trigger::Inactivity, Trigger::Lock, Trigger::Sleep] {
                let mut s = settings(IGNORE, IGNORE, IGNORE);
                *s.action_mut(trigger) = a;
                let mut m = Machine::default();
                let (away, back) = match trigger {
                    Trigger::Inactivity => (
                        m.poll(t("10:20"), mins(8), &ctx(Some(&e), &s)),
                        m.poll(t("10:59"), Duration::ZERO, &ctx(None, &s)),
                    ),
                    Trigger::Lock => (
                        m.session(SessionEvent::Lock, t("10:12"), &ctx(Some(&e), &s)),
                        m.session(SessionEvent::Unlock, t("10:59"), &ctx(None, &s)),
                    ),
                    Trigger::Sleep => (
                        m.session(SessionEvent::Sleep, t("10:12"), &ctx(Some(&e), &s)),
                        m.session(SessionEvent::Wake, t("10:59"), &ctx(None, &s)),
                    ),
                };
                let case = format!("{trigger:?} {at_event:?} + {on_return:?}");
                if at_event == AtEvent::Nothing {
                    assert_eq!(away, [], "{case}: keeps running");
                    assert_eq!(back, [], "{case}");
                    continue;
                }
                assert_eq!(away, [Output::StopAt(t("10:12"))], "{case}");
                match on_return {
                    OnReturn::Nothing => assert_eq!(back, [], "{case}: stays stopped"),
                    OnReturn::Continue => {
                        assert_eq!(back, [copy_at(Some(t("10:59")))], "{case}");
                    }
                    OnReturn::Ask => assert!(
                        matches!(&back[..], [Output::ShowPrompt(p)] if p.since == t("10:12") && p.until == t("10:59")),
                        "{case}: {back:?}"
                    ),
                }
            }
        }
    }
}

#[test]
fn all_ignored_keeps_running() {
    let s = settings(IGNORE, IGNORE, IGNORE);
    let e = entry();
    let c = ctx(Some(&e), &s);
    let mut m = Machine::default();
    assert_eq!(m.session(SessionEvent::Lock, t("10:00"), &c), []);
    assert_eq!(m.session(SessionEvent::Unlock, t("10:30"), &c), []);
    assert_eq!(
        poll_until(&mut m, t("10:30"), t("11:30"), t("10:30"), &c),
        []
    );
}

#[test]
fn no_action_without_a_running_entry() {
    let s = settings(ASK, ASK, ASK);
    let c = ctx(None, &s);
    let mut m = Machine::default();
    assert_eq!(m.poll(t("11:00"), mins(60), &c), []);
    assert_eq!(m.session(SessionEvent::Sleep, t("11:00"), &c), []);
    assert_eq!(m.session(SessionEvent::Wake, t("12:00"), &c), []);
    assert_eq!(
        m.poll_interval(&c, t("12:00")),
        None,
        "no polling while nothing runs"
    );
}

#[test]
fn lid_closed_is_idle_from_sleep_to_wake() {
    let s = settings(ASK, ASK, ASK);
    let e = entry();
    let mut m = Machine::default();
    assert_eq!(
        m.session(SessionEvent::Sleep, t("12:30"), &ctx(Some(&e), &s)),
        [Output::StopAt(t("12:30"))],
        "at once, regardless of the threshold"
    );
    let out = m.session(SessionEvent::Wake, t("13:15"), &ctx(None, &s));
    assert!(
        matches!(&out[..], [Output::ShowPrompt(p)] if p.since == t("12:30") && p.until == t("13:15"))
    );
}

#[test]
fn away_covers_inactivity_and_lock_but_not_sleep() {
    let s = settings(ASK, ASK, ASK);
    let e = entry();
    let mut m = Machine::default();
    assert_eq!(m.away(), None);
    m.poll(t("10:20"), mins(8), &ctx(Some(&e), &s));
    assert_eq!(m.away(), Some(t("10:12")));
    m.poll(t("10:21"), Duration::ZERO, &ctx(None, &s));
    m.answer(Answer::StayStopped, t("10:21"), &ctx(None, &s));
    assert_eq!(m.away(), None, "back");
    let mut m = Machine::default();
    m.session(SessionEvent::Lock, t("11:00"), &ctx(Some(&e), &s));
    assert_eq!(m.away(), Some(t("11:00")));
    let mut m = Machine::default();
    m.session(SessionEvent::Sleep, t("12:30"), &ctx(Some(&e), &s));
    assert_eq!(m.away(), None, "sleep runs on the wall clock");
}

#[test]
fn ignored_inactivity_and_lock_still_count_as_away() {
    let s = settings(IGNORE, IGNORE, IGNORE);
    let e = entry();
    let c = ctx(Some(&e), &s);
    let mut m = Machine::default();
    assert_eq!(m.poll(t("10:15"), mins(3), &c), []);
    assert_eq!(m.away(), None, "below the threshold");
    assert_eq!(
        m.poll(t("10:20"), mins(8), &c),
        [],
        "the entry keeps running"
    );
    assert_eq!(m.away(), Some(t("10:12")));
    assert_eq!(
        m.poll_interval(&c, t("10:20")),
        Some(POLL_AWAY),
        "notice the return soon"
    );
    assert_eq!(
        m.poll_interval(&c, t("10:30")),
        Some(POLL_ACTIVE),
        "no 5 s wakeups for long"
    );
    assert_eq!(
        m.poll_interval(&ctx(None, &s), t("10:20")),
        Some(POLL_AWAY),
        "still read after the entry stopped elsewhere"
    );
    let mut stopped = m.clone();
    stopped.poll(t("10:21"), mins(9), &ctx(None, &s));
    assert_eq!(stopped.away(), None, "nothing runs: not away");
    // Locked while away: still away since the last input.
    assert_eq!(m.session(SessionEvent::Lock, t("10:30"), &c), []);
    assert_eq!(m.away(), Some(t("10:12")));
    assert_eq!(m.session(SessionEvent::Unlock, t("10:40"), &c), []);
    assert_eq!(m.away(), None, "back");
    assert_eq!(m.session(SessionEvent::Lock, t("11:00"), &c), []);
    assert_eq!(m.away(), Some(t("11:00")));
    m.session(SessionEvent::Unlock, t("11:10"), &c);
    m.poll(t("11:11"), Duration::ZERO, &c);
    assert_eq!(m.away(), None);
}

#[test]
fn different_settings_per_trigger() {
    let s = settings(CONTINUE, STOP, IGNORE);
    let e = entry();
    let mut m = Machine::default();
    assert_eq!(
        m.session(SessionEvent::Sleep, t("12:30"), &ctx(Some(&e), &s)),
        [Output::StopAt(t("12:30"))]
    );
    assert_eq!(
        m.session(SessionEvent::Wake, t("13:15"), &ctx(None, &s)),
        [],
        "nothing starts"
    );

    let mut m = Machine::default();
    assert_eq!(
        m.session(SessionEvent::Lock, t("14:00"), &ctx(Some(&e), &s)),
        [],
        "lock ignored"
    );
}

#[test]
fn missed_sleep_notification_starts_idle_at_the_last_tick() {
    let s = settings(ASK, ASK, ASK);
    let e = entry();
    let c = ctx(Some(&e), &s);
    let mut m = Machine::default();
    assert_eq!(m.poll(t("12:30"), Duration::ZERO, &c), []);
    // 45 minutes without a poll; input right after waking.
    let out = m.poll(t("13:15"), Duration::from_secs(10), &c);
    assert_eq!(out[0], Output::StopAt(t("12:30")));
    assert!(matches!(&out[1..], [Output::ShowPrompt(p)] if p.since == t("12:30")));

    // Sleep ignored: the gap is tracked time.
    let s = settings(ASK, IGNORE, ASK);
    let c = ctx(Some(&e), &s);
    let mut m = Machine::default();
    m.poll(t("12:30"), Duration::ZERO, &c);
    assert_eq!(m.poll(t("13:15"), Duration::from_secs(10), &c), []);
}

#[test]
fn a_gap_since_the_previous_run_counts_too() {
    let s = settings(ASK, ASK, ASK);
    let e = entry();
    let mut m = Machine::new(Some(t("18:00")));
    let out = m.poll(t("23:00"), mins(300), &ctx(Some(&e), &s));
    assert_eq!(
        out,
        [Output::StopAt(t("18:00"))],
        "still away: no prompt yet"
    );
    // Not before the entry started.
    let mut m = Machine::new(Some(t("08:00")));
    assert_eq!(m.poll(t("09:01"), Duration::ZERO, &ctx(Some(&e), &s)), []);
}

#[test]
fn lock_not_counted_when_ignored() {
    let s = settings(ASK, ASK, IGNORE);
    let e = entry();
    let c = ctx(Some(&e), &s);
    let mut m = Machine::default();
    m.poll(t("13:59"), Duration::ZERO, &c);
    assert_eq!(m.session(SessionEvent::Lock, t("14:00"), &c), []);
    // Polls while locked measure nothing.
    assert_eq!(
        poll_until(&mut m, t("14:00"), t("14:39"), t("14:00"), &c),
        []
    );
    assert_eq!(m.session(SessionEvent::Unlock, t("14:40"), &c), []);
    assert_eq!(
        m.poll(t("14:41"), Duration::ZERO, &c),
        [],
        "typing at 14:41"
    );
}

#[test]
fn sleep_not_counted_when_ignored() {
    let s = settings(ASK, IGNORE, ASK);
    let e = entry();
    let c = ctx(Some(&e), &s);
    let mut m = Machine::default();
    assert_eq!(m.session(SessionEvent::Sleep, t("12:30"), &c), []);
    assert_eq!(m.session(SessionEvent::Wake, t("13:15"), &c), []);
    assert_eq!(m.poll(t("13:16"), Duration::ZERO, &c), []);
}

#[test]
fn inactive_after_unlock_counts_from_unlock() {
    let s = settings(ASK, ASK, IGNORE);
    let e = entry();
    let c = ctx(Some(&e), &s);
    let mut m = Machine::default();
    m.session(SessionEvent::Lock, t("14:00"), &c);
    m.session(SessionEvent::Unlock, t("14:40"), &c);
    // No input since 13:58 (before the lock).
    let out = poll_until(&mut m, t("14:40"), t("14:50"), t("13:58"), &c);
    assert_eq!(out.len(), 1);
    assert!(out[0].0 >= t("14:45"));
    assert_eq!(out[0].1, [Output::StopAt(t("14:40"))]);
}

#[test]
fn an_ended_entry_is_not_ended_twice_before_core_catches_up() {
    let s = settings(STOP, ASK, ASK);
    let e = entry();
    let c = ctx(Some(&e), &s);
    let mut m = Machine::default();
    assert_eq!(
        m.poll(t("10:20"), mins(8), &c),
        [Output::StopAt(t("10:12"))]
    );
    // The next poll still sees it running (snapshot not in yet).
    assert_eq!(
        m.poll(t("10:20") + SignedDuration::from_secs(30), mins(9), &c),
        []
    );
    assert_eq!(m.session(SessionEvent::Lock, t("10:21"), &c), []);
}

#[test]
fn locked_while_away_stops_polling_until_unlock() {
    let s = settings(CONTINUE, ASK, IGNORE);
    let e = entry();
    let mut m = Machine::default();
    m.poll(t("10:20"), mins(8), &ctx(Some(&e), &s));
    let c = ctx(None, &s);
    assert_eq!(m.session(SessionEvent::Lock, t("10:25"), &c), []);
    assert_eq!(
        m.poll_interval(&c, t("10:26")),
        None,
        "no wakeups behind the lock"
    );
    // Stray input readings while locked do not count as a return.
    assert_eq!(m.poll(t("10:30"), Duration::ZERO, &c), []);
    assert_eq!(m.session(SessionEvent::Unlock, t("10:59"), &c), []);
    assert_eq!(m.poll_interval(&c, t("10:59")), Some(POLL_ACTIVE));
    assert_eq!(
        m.poll(t("11:00"), Duration::from_secs(30), &c),
        [copy_at(Some(t("10:59") + SignedDuration::from_secs(30)))]
    );
}

#[test]
fn idle_never_starts_before_the_entry() {
    let s = settings(STOP, ASK, ASK);
    let mut e = entry();
    e.start = t("10:15");
    let mut m = Machine::default();
    // No input since 10:00, entry started (from the tray) at 10:15.
    assert_eq!(m.poll(t("10:18"), mins(18), &ctx(Some(&e), &s)), []);
    assert_eq!(
        m.poll(t("10:20"), mins(20), &ctx(Some(&e), &s)),
        [Output::StopAt(t("10:15"))]
    );
}

#[test]
fn a_long_ignored_lock_is_not_a_missed_sleep() {
    let s = settings(ASK, ASK, IGNORE);
    let e = entry();
    let c = ctx(Some(&e), &s);
    let mut m = Machine::default();
    m.poll(t("13:59"), Duration::ZERO, &c);
    m.session(SessionEvent::Lock, t("14:00"), &c);
    assert_eq!(
        m.poll_interval(&c, t("14:30")),
        None,
        "no polls while locked"
    );
    m.session(SessionEvent::Unlock, t("15:00"), &c);
    assert_eq!(
        m.poll(
            t("15:00") + SignedDuration::from_secs(30),
            Duration::ZERO,
            &c
        ),
        []
    );
}

#[test]
fn sleep_while_locked_with_lock_ignored_applies_the_sleep_setting() {
    let s = settings(ASK, STOP, IGNORE);
    let e = entry();
    let c = ctx(Some(&e), &s);
    let mut m = Machine::default();
    m.session(SessionEvent::Lock, t("18:00"), &c);
    assert_eq!(
        m.session(SessionEvent::Sleep, t("18:05"), &c),
        [Output::StopAt(t("18:05"))]
    );
}

#[test]
fn wake_without_a_sleep_event_finds_the_gap() {
    let s = settings(ASK, ASK, ASK);
    let e = entry();
    let c = ctx(Some(&e), &s);
    let mut m = Machine::default();
    m.poll(t("12:30"), Duration::ZERO, &c);
    let out = m.session(SessionEvent::Wake, t("13:15"), &c);
    assert_eq!(out[0], Output::StopAt(t("12:30")));
    assert!(matches!(&out[1..], [Output::ShowPrompt(p)] if p.until == t("13:15")));
    // A short nap (no gap) changes nothing.
    let mut m = Machine::default();
    m.poll(t("12:30"), Duration::ZERO, &c);
    assert_eq!(m.session(SessionEvent::Wake, t("12:32"), &c), []);
}

#[test]
fn an_entry_started_elsewhere_drops_the_pending_decision() {
    let s = settings(ASK, ASK, ASK);
    let mut m = asked(s);
    let other = TimeEntry::started(t("11:00"));
    assert!(
        !m.entry_started_elsewhere(&ctx(None, &s)),
        "nothing new runs"
    );
    assert!(
        m.entry_started_elsewhere(&ctx(Some(&other), &s)),
        "prompt closes"
    );
    assert_eq!(
        m.answer(Answer::Resume, t("15:00"), &ctx(Some(&other), &s)),
        []
    );
    // The new entry is watched again.
    assert_eq!(
        m.poll_interval(&ctx(Some(&other), &s), t("11:01")),
        Some(POLL_ACTIVE)
    );

    // Still away (ask) when something starts: no prompt on return.
    let e = entry();
    let mut m = Machine::default();
    m.poll(t("10:20"), mins(8), &ctx(Some(&e), &s));
    assert!(
        !m.entry_started_elsewhere(&ctx(Some(&e), &s)),
        "the ended entry itself"
    );
    assert!(
        !m.entry_started_elsewhere(&ctx(Some(&other), &s)),
        "no prompt open yet"
    );
    assert_eq!(m.paused(), None);
}

#[test]
fn continue_with_breaks_records_the_idle_time_as_a_break() {
    let s = settings(CONTINUE, ASK, ASK);
    let e = entry();
    let mut m = Machine::default();
    assert_eq!(
        m.poll(t("10:20"), mins(8), &break_ctx(Some(&e), &s)),
        [Output::TakeBreak {
            break_type: "Break".into(),
            at: t("10:12")
        }]
    );
    assert_eq!(m.paused(), None, "the tray shows the break, not paused");
    let b = idle_break("10:12");
    // Idle while the break runs changes nothing.
    assert_eq!(m.poll(t("10:40"), mins(28), &break_ctx(Some(&b), &s)), []);
    assert_eq!(
        m.poll(t("10:59"), Duration::ZERO, &break_ctx(Some(&b), &s)),
        [Output::EndBreak {
            at: Some(t("10:59"))
        }]
    );
}

#[test]
fn ask_with_breaks_maps_every_answer() {
    let s = settings(ASK, ASK, ASK);
    let e = entry();
    let b = idle_break("10:12");
    let away = |m: &mut Machine| {
        assert_eq!(
            m.poll(t("10:20"), mins(8), &break_ctx(Some(&e), &s)),
            [Output::TakeBreak {
                break_type: "Break".into(),
                at: t("10:12")
            }]
        );
        let out = m.poll(t("10:59"), Duration::ZERO, &break_ctx(Some(&b), &s));
        assert!(matches!(out[..], [Output::ShowPrompt(_)]), "{out:?}");
    };
    let c = break_ctx(Some(&b), &s);
    // Resume: end the break now.
    let mut m = Machine::default();
    away(&mut m);
    assert_eq!(
        m.answer(Answer::Resume, t("11:00"), &c),
        [Output::EndBreak { at: None }]
    );
    // Keep the idle time: no break, A continues from idle start.
    let mut m = Machine::default();
    away(&mut m);
    assert_eq!(
        m.answer(Answer::KeepIdleTime, t("11:00"), &c),
        [Output::DiscardBreak(b.id), copy_at(Some(t("10:12")))]
    );
    // Stay stopped: no break, A ended at idle start.
    let mut m = Machine::default();
    away(&mut m);
    assert_eq!(
        m.answer(Answer::StayStopped, t("11:00"), &c),
        [Output::DiscardBreak(b.id)]
    );
    // Assign: the break is replaced by an entry for the chosen task.
    let mut m = Machine::default();
    away(&mut m);
    let names = StartRequest {
        project: Some("Support".into()),
        ..StartRequest::default()
    };
    let out = m.answer(
        Answer::Assign {
            names,
            then_resume: false,
        },
        t("11:00"),
        &c,
    );
    assert!(
        matches!(&out[..], [Output::DiscardBreak(id), Output::Create(x)]
            if *id == b.id && x.start == t("10:12") && x.end == Some(t("10:59"))),
        "{out:?}"
    );
}

#[test]
fn stop_without_a_return_ignores_breaks() {
    let s = settings(STOP, ASK, ASK);
    let e = entry();
    let mut m = Machine::default();
    assert_eq!(
        m.poll(t("10:20"), mins(8), &break_ctx(Some(&e), &s)),
        [Output::StopAt(t("10:12"))]
    );
}

#[test]
fn answer_after_the_break_ended_elsewhere_resumes_normally() {
    let s = settings(ASK, ASK, ASK);
    let e = entry();
    let b = idle_break("10:12");
    let mut m = Machine::default();
    m.poll(t("10:20"), mins(8), &break_ctx(Some(&e), &s));
    m.poll(t("10:59"), Duration::ZERO, &break_ctx(Some(&b), &s));
    // The break was stopped from the tray before the answer.
    assert_eq!(
        m.answer(Answer::Resume, t("11:00"), &break_ctx(None, &s)),
        [copy_at(None)]
    );
}

#[test]
fn break_ended_elsewhere_while_away_is_left_alone() {
    let s = settings(CONTINUE, ASK, ASK);
    let e = entry();
    let mut m = Machine::default();
    m.poll(t("10:20"), mins(8), &break_ctx(Some(&e), &s));
    // The user stopped the break from another device: nothing runs.
    assert_eq!(m.poll(t("10:59"), Duration::ZERO, &break_ctx(None, &s)), []);
}
