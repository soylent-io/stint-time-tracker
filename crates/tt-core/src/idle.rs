//! Idle detection: settings and the state machine that turns inactivity,
//! sleep and screen lock into actions on the running entry.
//!
//! Pure: inputs carry their time, outputs are requests the app sends to the
//! core worker (normal stop/start/new-entry commands, so providers need
//! nothing new).

use std::time::Duration;

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use crate::model::{EntryId, TimeEntry};
use crate::timer::StartRequest;

/// What happens to the running entry at the event (idle, lock, sleep).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AtEvent {
    /// The entry keeps running.
    #[default]
    Nothing,
    /// End the entry at the event (idle: at the last input).
    Stop,
}

impl AtEvent {
    pub const ALL: [Self; 2] = [Self::Nothing, Self::Stop];
}

impl std::fmt::Display for AtEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Nothing => "Nothing",
            Self::Stop => "Stop",
        })
    }
}

/// What happens when the user returns after [`AtEvent::Stop`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OnReturn {
    /// Stay stopped.
    Nothing,
    /// Ask what to do with the time away.
    #[default]
    Ask,
    /// Start a copy of the entry.
    Continue,
}

impl OnReturn {
    pub const ALL: [Self; 3] = [Self::Nothing, Self::Ask, Self::Continue];
}

impl std::fmt::Display for OnReturn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Nothing => "Nothing",
            Self::Ask => "Ask to continue",
            Self::Continue => "Continue",
        })
    }
}

/// A trigger's two settings. `on_return` is kept while `at_event` is
/// Nothing, but applies only with Stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct AwayAction {
    pub at_event: AtEvent,
    pub on_return: OnReturn,
}

impl AwayAction {
    pub const fn new(at_event: AtEvent, on_return: OnReturn) -> Self {
        Self {
            at_event,
            on_return,
        }
    }

    /// Stop, then ask on return.
    pub const ASK: Self = Self::new(AtEvent::Stop, OnReturn::Ask);
    /// Stop, then continue on return.
    pub const CONTINUE: Self = Self::new(AtEvent::Stop, OnReturn::Continue);
    /// Stop, and stay stopped.
    pub const STOP: Self = Self::new(AtEvent::Stop, OnReturn::Nothing);
    /// The event is ignored; On return keeps its preset.
    pub const IGNORE: Self = Self::new(AtEvent::Nothing, OnReturn::Ask);

    /// The event ends the running entry.
    pub fn stops(self) -> bool {
        self.at_event == AtEvent::Stop
    }

    /// An action saved by earlier versions (one value per trigger).
    /// "ask", their default, becomes this trigger's new `default`.
    fn from_old(value: &str, default: Self) -> Option<Self> {
        Some(match value {
            "ask" => default,
            "pause" => Self::CONTINUE,
            "stop" => Self::STOP,
            "notify" | "none" => Self::IGNORE,
            _ => return None,
        })
    }

    /// Reads the new table or an old action; anything unreadable takes
    /// `default`, key by key.
    fn read(value: toml::Value, default: Self) -> Self {
        fn key<T: serde::de::DeserializeOwned>(t: &mut toml::Table, k: &str) -> Option<T> {
            t.remove(k)?.try_into().ok()
        }
        match value {
            toml::Value::String(old) => Self::from_old(&old, default).unwrap_or(default),
            toml::Value::Table(mut t) => Self {
                at_event: key(&mut t, "at_event").unwrap_or(default.at_event),
                on_return: key(&mut t, "on_return").unwrap_or(default.on_return),
            },
            _ => default,
        }
    }
}

macro_rules! read_action {
    ($name:ident, $default:expr) => {
        fn $name<'de, D: serde::Deserializer<'de>>(d: D) -> Result<AwayAction, D::Error> {
            Ok(AwayAction::read(toml::Value::deserialize(d)?, $default))
        }
    };
}
// serde passes no argument to `deserialize_with`: one reader per default.
read_action!(read_inactivity, AwayAction::IGNORE);
read_action!(read_sleep, AwayAction::ASK);
read_action!(read_lock, AwayAction::ASK);

/// `[idle]` in the settings file. Unreadable values take their default;
/// one-word actions of earlier versions are converted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IdleSettings {
    /// Minutes without input before the user counts as idle (1–120).
    #[serde(deserialize_with = "crate::settings::lenient")]
    pub threshold_minutes: u32,
    /// With Stop and a return of Ask or Continue, idle time becomes a
    /// break instead of a gap (only while breaks are in use and supported).
    pub record_as_break: bool,
    #[serde(deserialize_with = "read_inactivity")]
    pub inactivity: AwayAction,
    #[serde(deserialize_with = "read_sleep")]
    pub sleep: AwayAction,
    #[serde(deserialize_with = "read_lock")]
    pub lock: AwayAction,
}

impl Default for IdleSettings {
    fn default() -> Self {
        Self {
            threshold_minutes: DEFAULT_THRESHOLD_MINUTES,
            record_as_break: false,
            inactivity: AwayAction::IGNORE,
            sleep: AwayAction::ASK,
            lock: AwayAction::ASK,
        }
    }
}

pub const THRESHOLD_MINUTES: std::ops::RangeInclusive<u32> = 1..=120;
const DEFAULT_THRESHOLD_MINUTES: u32 = 5;

impl IdleSettings {
    pub fn threshold(&self) -> SignedDuration {
        let minutes = self
            .threshold_minutes
            .clamp(*THRESHOLD_MINUTES.start(), *THRESHOLD_MINUTES.end());
        SignedDuration::from_mins(i64::from(minutes))
    }

    pub fn action(&self, trigger: Trigger) -> AwayAction {
        match trigger {
            Trigger::Inactivity => self.inactivity,
            Trigger::Sleep => self.sleep,
            Trigger::Lock => self.lock,
        }
    }

    pub fn action_mut(&mut self, trigger: Trigger) -> &mut AwayAction {
        match trigger {
            Trigger::Inactivity => &mut self.inactivity,
            Trigger::Sleep => &mut self.sleep,
            Trigger::Lock => &mut self.lock,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    Inactivity,
    Sleep,
    Lock,
}

/// Sleep, wake, screen lock and unlock, as reported by the OS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionEvent {
    Sleep,
    Wake,
    Lock,
    Unlock,
}

/// How often input idle time is read while an entry runs.
pub const POLL_ACTIVE: Duration = Duration::from_secs(30);
/// How often it is read while the user is away, to notice the return; after
/// [`AWAY_BACKOFF`] away, [`POLL_ACTIVE`] again (no 5 s wakeups overnight).
pub const POLL_AWAY: Duration = Duration::from_secs(5);
pub const AWAY_BACKOFF: SignedDuration = SignedDuration::from_mins(10);
/// Polls can be late by up to one interval; a gap beyond threshold + this
/// is a sleep nobody reported.
const POLL_SLACK: SignedDuration = SignedDuration::from_secs(60);

/// Input this much after idle start counts as a return.
const RESUME_TOLERANCE: SignedDuration = SignedDuration::from_secs(2);

/// The idle period shown in the return prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Period {
    pub since: Timestamp,
    pub until: Timestamp,
    /// The entry that was ended at `since`.
    pub entry: TimeEntry,
}

/// The user's answer to the return prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// Start a copy of the entry now.
    Resume,
    /// Count the idle time: continue the entry from idle start without a gap.
    KeepIdleTime,
    /// An entry for the idle period with these names; then optionally a copy
    /// of the original from now.
    Assign {
        names: StartRequest,
        then_resume: bool,
    },
    StayStopped,
}

/// Requests for the core worker and the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    /// End the running entry at this time.
    StopAt(Timestamp),
    Start(StartRequest),
    /// A finished entry (idle time assigned to another task).
    Create(TimeEntry),
    ShowPrompt(Period),
    /// Switch from the running work entry to a break of this type at `at`.
    TakeBreak {
        break_type: String,
        at: Timestamp,
    },
    /// End the running break and resume the work before it; `None` = now.
    EndBreak {
        at: Option<Timestamp>,
    },
    /// Delete this running break (its time is accounted otherwise).
    DiscardBreak(EntryId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum State {
    /// Inactivity counts from the later of last input and `baseline`.
    Active {
        baseline: Option<Timestamp>,
    },
    /// Asleep or locked since `since` while that trigger is ignored:
    /// inactivity is not measured.
    Suspended {
        trigger: Trigger,
        since: Timestamp,
    },
    /// Away since `since`; `entry` was running then. `locked`: the screen
    /// locked meanwhile, so input cannot return before unlock.
    Idle {
        trigger: Trigger,
        resume: Resume,
        since: Timestamp,
        entry: TimeEntry,
        locked: bool,
        /// A break runs since `since` instead of a gap.
        on_break: bool,
    },
    AwaitingDecision {
        period: Period,
        on_break: bool,
    },
}

/// How an entry stopped by idle comes back (On return other than Nothing,
/// which ends idle at once).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Resume {
    Ask,
    Continue,
}

/// What the machine needs to know about the world for one step.
#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    pub running: Option<&'a TimeEntry>,
    pub settings: &'a IdleSettings,
    /// The provider accepts a start in the past.
    pub backdated_start: bool,
    /// Record idle time as a break of this type (On return Ask or
    /// Continue); set only while breaks are in use and supported.
    pub idle_break: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Machine {
    state: State,
    /// Last input-idle reading; a later one far beyond the poll interval
    /// means the computer slept without telling us.
    last_poll: Option<Timestamp>,
    /// Entry this machine ended; it may still look running until the core's
    /// next snapshot.
    ended: Option<EntryId>,
    /// Inactive beyond the threshold since then while inactivity is
    /// ignored: not acted on, but still away (Pomodoro freezes).
    ignored_since: Option<Timestamp>,
}

impl Default for Machine {
    fn default() -> Self {
        Self::new(None)
    }
}

impl Machine {
    /// `last_tick`: the last poll of a previous run, if known, to notice a
    /// gap (sleep or shutdown) at the first poll.
    pub fn new(last_tick: Option<Timestamp>) -> Self {
        Self {
            state: State::Active { baseline: None },
            last_poll: last_tick,
            ended: None,
            ignored_since: None,
        }
    }

    /// Entry ended with On return Ask or Continue, and when, while the
    /// user is away (not when a break covers the time).
    pub fn paused(&self) -> Option<(&TimeEntry, Timestamp)> {
        match &self.state {
            State::Idle {
                since,
                entry,
                on_break: false,
                ..
            } => Some((entry, *since)),
            _ => None,
        }
    }

    /// An entry was stopped for time away, and its return or the answer is
    /// still to come. Only this machine knows of it.
    pub fn is_pending(&self) -> bool {
        matches!(
            self.state,
            State::Idle { .. } | State::AwaitingDecision { .. }
        )
    }

    /// Since when the user is away by inactivity or screen lock (not sleep:
    /// the wall clock runs on there), also while that trigger is ignored.
    pub fn away(&self) -> Option<Timestamp> {
        match &self.state {
            State::Idle { trigger, since, .. } if *trigger != Trigger::Sleep => Some(*since),
            State::Suspended {
                trigger: Trigger::Lock,
                since,
            } => Some(*since),
            State::Active { .. } => self.ignored_since,
            _ => None,
        }
    }

    #[cfg(test)]
    fn awaiting(&self) -> Option<&Period> {
        match &self.state {
            State::AwaitingDecision { period, .. } => Some(period),
            _ => None,
        }
    }

    /// The poll interval at `now`, or `None` when idle time needs no reading.
    pub fn poll_interval(&self, ctx: &Context<'_>, now: Timestamp) -> Option<Duration> {
        match &self.state {
            State::Idle {
                trigger: Trigger::Inactivity | Trigger::Sleep,
                locked: false,
                since,
                ..
            } if now.duration_since(*since) < AWAY_BACKOFF => Some(POLL_AWAY),
            State::Idle {
                trigger: Trigger::Inactivity | Trigger::Sleep,
                locked: false,
                ..
            } => Some(POLL_ACTIVE),
            // Away while inactivity is ignored: notice the return soon (and
            // that away ends if the entry stops elsewhere).
            State::Active { .. } if let Some(since) = self.ignored_since => {
                Some(if now.duration_since(since) < AWAY_BACKOFF {
                    POLL_AWAY
                } else {
                    POLL_ACTIVE
                })
            }
            State::Active { .. } if self.running(ctx).is_some() => Some(POLL_ACTIVE),
            _ => None,
        }
    }

    /// Input idle time `idle` read at `now`.
    pub fn poll(&mut self, now: Timestamp, idle: Duration, ctx: &Context<'_>) -> Vec<Output> {
        let last_input = now - SignedDuration::try_from(idle).unwrap_or(SignedDuration::MAX);
        let previous = self.last_poll.replace(now);
        let threshold = ctx.settings.threshold();
        self.ignored_since = None;
        match self.state {
            State::Active { baseline } => {
                let Some(running) = self.running(ctx) else {
                    return vec![];
                };
                if let Some(since) = missed_sleep(previous, now, running, ctx) {
                    let mut out = self.idle_started(Trigger::Sleep, since, ctx);
                    if last_input > since {
                        out.extend(self.resumed(last_input, ctx));
                    }
                    return out;
                }
                let since = [Some(last_input), baseline, Some(running.start)]
                    .into_iter()
                    .flatten()
                    .max()
                    .expect("not empty");
                if now.duration_since(since) < threshold {
                    vec![]
                } else if ctx.settings.inactivity.stops() {
                    self.idle_started(Trigger::Inactivity, since, ctx)
                } else {
                    self.ignored_since = Some(since);
                    vec![]
                }
            }
            // Input after idle start: back. Counters jitter (Wayland's is
            // derived from the threshold), so allow a little.
            State::Idle {
                trigger: Trigger::Inactivity | Trigger::Sleep,
                since,
                locked: false,
                ..
            } if last_input > since + RESUME_TOLERANCE => self.resumed(last_input, ctx),
            _ => vec![],
        }
    }

    pub fn session(
        &mut self,
        event: SessionEvent,
        at: Timestamp,
        ctx: &Context<'_>,
    ) -> Vec<Output> {
        let (trigger, starts) = match event {
            SessionEvent::Sleep => (Trigger::Sleep, true),
            SessionEvent::Lock => (Trigger::Lock, true),
            SessionEvent::Wake => (Trigger::Sleep, false),
            SessionEvent::Unlock => (Trigger::Lock, false),
        };
        // Wake and unlock are observed moments; the gap check measures from them.
        let previous = if starts {
            self.last_poll
        } else {
            self.last_poll.replace(at)
        };
        // Already away by ignored inactivity: that is when it began.
        let away_since = self.ignored_since.take().map_or(at, |s| s.min(at));
        match (&mut self.state, starts) {
            // Woke without a sleep notification: idle since the last reading.
            (State::Active { .. }, false) if trigger == Trigger::Sleep => {
                let Some(running) = self.running(ctx) else {
                    return vec![];
                };
                match missed_sleep(previous, at, running, ctx) {
                    Some(since) => {
                        let mut out = self.idle_started(Trigger::Sleep, since, ctx);
                        out.extend(self.resumed(at, ctx));
                        out
                    }
                    None => vec![],
                }
            }
            // Locked while lock is ignored, then asleep: the sleep setting applies.
            (
                State::Suspended {
                    trigger: Trigger::Lock,
                    ..
                },
                true,
            ) if trigger == Trigger::Sleep => {
                if !ctx.settings.sleep.stops() {
                    return vec![];
                }
                let out = self.idle_started(Trigger::Sleep, at, ctx);
                if let State::Idle { locked, .. } = &mut self.state {
                    *locked = true;
                }
                out
            }
            (State::Active { .. }, true) => {
                if self.running(ctx).is_none() {
                    return vec![];
                }
                if ctx.settings.action(trigger).stops() {
                    self.idle_started(trigger, at, ctx)
                } else {
                    self.state = State::Suspended {
                        trigger,
                        since: away_since,
                    };
                    vec![]
                }
            }
            (State::Suspended { trigger: t, .. }, false) if *t == trigger => {
                // Asleep or locked time is not inactivity.
                self.state = State::Active { baseline: Some(at) };
                vec![]
            }
            (State::Idle { trigger: t, .. }, false) if *t == trigger => self.resumed(at, ctx),
            // Away and the screen locks (or unlocks): no input before unlock.
            (State::Idle { locked, .. }, _) if trigger == Trigger::Lock => {
                *locked = starts;
                vec![]
            }
            _ => vec![],
        }
    }

    /// A new core snapshot: an entry started elsewhere (tray, start form,
    /// another device) while a decision is pending replaces it. Returns
    /// whether an open prompt is no longer needed.
    pub fn entry_started_elsewhere(&mut self, ctx: &Context<'_>) -> bool {
        let pending = matches!(
            self.state,
            State::AwaitingDecision { .. } | State::Idle { .. }
        );
        if !pending || self.running(ctx).is_none() {
            return false;
        }
        let prompt = matches!(self.state, State::AwaitingDecision { .. });
        self.state = State::Active { baseline: None };
        prompt
    }

    /// The running work entry, unless this machine already ended it. Idle
    /// during a break is ignored: being away is the point.
    fn running<'a>(&self, ctx: &Context<'a>) -> Option<&'a TimeEntry> {
        ctx.running
            .filter(|e| Some(e.id) != self.ended && !e.is_break())
    }

    fn idle_started(
        &mut self,
        trigger: Trigger,
        since: Timestamp,
        ctx: &Context<'_>,
    ) -> Vec<Output> {
        let Some(entry) = self.running(ctx) else {
            return vec![];
        };
        let action = ctx.settings.action(trigger);
        if !action.stops() {
            return vec![];
        }
        let since = since.max(entry.start);
        // Stop without a return ends the entry for good; Ask and Continue
        // may hold a break.
        let resume = match action.on_return {
            OnReturn::Nothing => None,
            OnReturn::Ask => Some(Resume::Ask),
            OnReturn::Continue => Some(Resume::Continue),
        };
        let idle_break = ctx.idle_break.filter(|_| resume.is_some());
        self.ended = Some(entry.id);
        let out = match idle_break {
            Some(break_type) => Output::TakeBreak {
                break_type: break_type.to_owned(),
                at: since,
            },
            None => Output::StopAt(since),
        };
        self.state = match resume {
            None => State::Active { baseline: None },
            Some(resume) => State::Idle {
                trigger,
                resume,
                since,
                entry: entry.clone(),
                locked: trigger == Trigger::Lock,
                on_break: idle_break.is_some(),
            },
        };
        vec![out]
    }

    fn resumed(&mut self, at: Timestamp, ctx: &Context<'_>) -> Vec<Output> {
        let State::Idle {
            resume,
            since,
            entry,
            on_break,
            ..
        } = std::mem::replace(&mut self.state, State::Active { baseline: Some(at) })
        else {
            return vec![];
        };
        // The break still runs unless something else replaced it.
        let break_runs = ctx.running.is_some_and(TimeEntry::is_break);
        match resume {
            Resume::Continue if on_break => {
                if break_runs {
                    vec![Output::EndBreak {
                        at: ctx.backdated_start.then_some(at),
                    }]
                } else {
                    vec![]
                }
            }
            // Something else started meanwhile (another device, the tray):
            // leave it alone.
            Resume::Continue if self.running(ctx).is_some() => vec![],
            Resume::Continue => vec![Output::Start(StartRequest {
                start: ctx.backdated_start.then_some(at),
                ..StartRequest::again(&entry)
            })],
            Resume::Ask => {
                let period = Period {
                    since,
                    until: at.max(since),
                    entry,
                };
                self.state = State::AwaitingDecision {
                    period: period.clone(),
                    on_break: on_break && break_runs,
                };
                vec![Output::ShowPrompt(period)]
            }
        }
    }

    /// The user's answer at `now`; ignored unless a prompt is open.
    pub fn answer(&mut self, answer: Answer, now: Timestamp, ctx: &Context<'_>) -> Vec<Output> {
        let State::AwaitingDecision { period, on_break } = std::mem::replace(
            &mut self.state,
            State::Active {
                baseline: Some(now),
            },
        ) else {
            return vec![];
        };
        // The break may have ended elsewhere since the prompt opened.
        if on_break && ctx.running.is_some_and(TimeEntry::is_break) {
            // Resuming ends the break; any other answer removes it first.
            if answer == Answer::Resume {
                return vec![Output::EndBreak { at: None }];
            }
            let mut out: Vec<Output> = ctx
                .running
                .map(|e| Output::DiscardBreak(e.id))
                .into_iter()
                .collect();
            out.extend(Self::answered(answer, &period, now, ctx));
            return out;
        }
        Self::answered(answer, &period, now, ctx)
    }

    /// The outputs for an answer once no break covers the idle period.
    fn answered(answer: Answer, period: &Period, now: Timestamp, ctx: &Context<'_>) -> Vec<Output> {
        let copy = StartRequest::again(&period.entry);
        match answer {
            Answer::Resume => vec![Output::Start(copy)],
            // From idle start, as if never stopped.
            Answer::KeepIdleTime if ctx.backdated_start => vec![Output::Start(StartRequest {
                start: Some(period.since),
                ..copy
            })],
            // No backdated start: the idle period as its own entry, then on.
            Answer::KeepIdleTime => vec![
                Output::Create(finished(&copy, period.since, now)),
                Output::Start(copy),
            ],
            Answer::Assign { names, then_resume } => {
                let mut out = vec![Output::Create(finished(&names, period.since, period.until))];
                if then_resume {
                    out.push(Output::Start(copy));
                }
                out
            }
            Answer::StayStopped => vec![],
        }
    }
}

/// A gap far beyond the poll interval since `previous`: slept (or was off)
/// without a notification. The idle start, unless sleep is ignored.
fn missed_sleep(
    previous: Option<Timestamp>,
    now: Timestamp,
    running: &TimeEntry,
    ctx: &Context<'_>,
) -> Option<Timestamp> {
    let previous = previous?;
    (ctx.settings.sleep.stops()
        && now.duration_since(previous) > ctx.settings.threshold() + POLL_SLACK
        && previous > running.start)
        .then_some(previous)
}

fn finished(names: &StartRequest, start: Timestamp, end: Timestamp) -> TimeEntry {
    TimeEntry {
        end: Some(end),
        ..names.clone().into_entry(start, end)
    }
}

#[cfg(test)]
mod tests;
