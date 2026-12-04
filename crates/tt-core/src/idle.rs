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

/// What happens to the running entry when the user goes idle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IdleAction {
    /// End the entry at idle start; on return ask what to do with the time.
    #[default]
    Ask,
    /// One notification; the entry keeps running.
    Notify,
    /// End the entry at idle start; on return start a copy.
    Pause,
    /// End the entry at idle start.
    Stop,
    None,
}

impl IdleAction {
    /// In the order the Settings help text explains them.
    pub const ALL: [Self; 5] = [Self::Ask, Self::Pause, Self::Stop, Self::Notify, Self::None];
}

impl std::fmt::Display for IdleAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Ask => "Ask",
            Self::Notify => "Notify",
            Self::Pause => "Pause",
            Self::Stop => "Stop",
            Self::None => "Nothing",
        })
    }
}

/// `[idle]` in the settings file. Unreadable values take their default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IdleSettings {
    /// Minutes without input before the user counts as idle (1–120).
    #[serde(deserialize_with = "crate::settings::lenient")]
    pub threshold_minutes: u32,
    #[serde(deserialize_with = "crate::settings::lenient")]
    pub inactivity: IdleAction,
    #[serde(deserialize_with = "crate::settings::lenient")]
    pub sleep: IdleAction,
    #[serde(deserialize_with = "crate::settings::lenient")]
    pub lock: IdleAction,
    /// With `ask` or `pause`, idle time becomes a break instead of a gap
    /// (only while breaks are in use and supported).
    pub record_as_break: bool,
}

impl Default for IdleSettings {
    fn default() -> Self {
        Self {
            threshold_minutes: DEFAULT_THRESHOLD_MINUTES,
            inactivity: IdleAction::Ask,
            sleep: IdleAction::Ask,
            lock: IdleAction::Ask,
            record_as_break: false,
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

    pub fn action(&self, trigger: Trigger) -> IdleAction {
        *self.action_slot(trigger)
    }

    pub fn set_action(&mut self, trigger: Trigger, action: IdleAction) {
        *self.action_slot_mut(trigger) = action;
    }

    fn action_slot(&self, trigger: Trigger) -> &IdleAction {
        match trigger {
            Trigger::Inactivity => &self.inactivity,
            Trigger::Sleep => &self.sleep,
            Trigger::Lock => &self.lock,
        }
    }

    fn action_slot_mut(&mut self, trigger: Trigger) -> &mut IdleAction {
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
    Notify(NotifyIdle),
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

/// "Idle since …, the timer is still running."
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotifyIdle {
    pub since: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum State {
    /// Inactivity counts from the later of last input and `baseline`.
    Active {
        baseline: Option<Timestamp>,
    },
    /// Asleep or locked with action `none`: inactivity is not measured.
    Suspended {
        trigger: Trigger,
    },
    /// Away since `since`; `entry` was running then. `locked`: the screen
    /// locked meanwhile, so input cannot return before unlock.
    Idle {
        trigger: Trigger,
        action: IdleAction,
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

/// What the machine needs to know about the world for one step.
#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    pub running: Option<&'a TimeEntry>,
    pub settings: &'a IdleSettings,
    /// The provider accepts a start in the past.
    pub backdated_start: bool,
    /// Record idle time as a break of this type (`ask` and `pause`); set
    /// only while breaks are in use and supported.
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
        }
    }

    /// Entry ended by `pause` or `ask`, and when, while the user is away
    /// (not when a break covers the time).
    pub fn paused(&self) -> Option<(&TimeEntry, Timestamp)> {
        match &self.state {
            State::Idle {
                action: IdleAction::Pause | IdleAction::Ask,
                since,
                entry,
                on_break: false,
                ..
            } => Some((entry, *since)),
            _ => None,
        }
    }

    /// Since when the user is away by inactivity or screen lock (not sleep:
    /// the wall clock runs on there), while the machine counts them idle.
    pub fn away(&self) -> Option<Timestamp> {
        match &self.state {
            State::Idle { trigger, since, .. } if *trigger != Trigger::Sleep => Some(*since),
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
            State::Active { .. } if self.running(ctx).is_some() => Some(POLL_ACTIVE),
            _ => None,
        }
    }

    /// Input idle time `idle` read at `now`.
    pub fn poll(&mut self, now: Timestamp, idle: Duration, ctx: &Context<'_>) -> Vec<Output> {
        let last_input = now - SignedDuration::try_from(idle).unwrap_or(SignedDuration::MAX);
        let previous = self.last_poll.replace(now);
        let threshold = ctx.settings.threshold();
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
                if ctx.settings.inactivity == IdleAction::None {
                    return vec![];
                }
                let since = [Some(last_input), baseline, Some(running.start)]
                    .into_iter()
                    .flatten()
                    .max()
                    .expect("not empty");
                if now.duration_since(since) >= threshold {
                    self.idle_started(Trigger::Inactivity, since, ctx)
                } else {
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
            // Locked with action `none`, then asleep: the sleep action applies.
            (
                State::Suspended {
                    trigger: Trigger::Lock,
                },
                true,
            ) if trigger == Trigger::Sleep => {
                if ctx.settings.sleep == IdleAction::None {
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
                if ctx.settings.action(trigger) == IdleAction::None {
                    self.state = State::Suspended { trigger };
                    vec![]
                } else {
                    self.idle_started(trigger, at, ctx)
                }
            }
            (State::Suspended { trigger: t }, false) if *t == trigger => {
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
            State::AwaitingDecision { .. }
                | State::Idle {
                    action: IdleAction::Ask | IdleAction::Pause,
                    ..
                }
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
        let since = since.max(entry.start);
        // Stop ends the entry for good; Pause and Ask may hold a break.
        let idle_break = ctx.idle_break.filter(|_| action != IdleAction::Stop);
        let out = match action {
            IdleAction::None => return vec![],
            IdleAction::Notify => Output::Notify(NotifyIdle { since }),
            IdleAction::Stop | IdleAction::Pause | IdleAction::Ask => {
                self.ended = Some(entry.id);
                match idle_break {
                    Some(break_type) => Output::TakeBreak {
                        break_type: break_type.to_owned(),
                        at: since,
                    },
                    None => Output::StopAt(since),
                }
            }
        };
        self.state = if action == IdleAction::Stop {
            State::Active { baseline: None }
        } else {
            State::Idle {
                trigger,
                action,
                since,
                entry: entry.clone(),
                locked: trigger == Trigger::Lock,
                on_break: idle_break.is_some(),
            }
        };
        vec![out]
    }

    fn resumed(&mut self, at: Timestamp, ctx: &Context<'_>) -> Vec<Output> {
        let State::Idle {
            action,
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
        match action {
            IdleAction::Pause if on_break => {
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
            IdleAction::Pause if self.running(ctx).is_some() => vec![],
            IdleAction::Pause => vec![Output::Start(StartRequest {
                start: ctx.backdated_start.then_some(at),
                ..StartRequest::again(&entry)
            })],
            IdleAction::Ask => {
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
            _ => vec![],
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
    (ctx.settings.sleep != IdleAction::None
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
