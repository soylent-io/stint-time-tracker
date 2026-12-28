//! Pomodoro: work and break phases on the wall clock, linked to tracking
//! through the ordinary commands (it never talks to providers).

use std::fmt;

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use crate::Notice;
use crate::model::TimeEntry;
use crate::timer::StartRequest;
use crate::worker::Command;

/// What happens to tracking during a Pomodoro break.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BreakBehavior {
    #[default]
    KeepTracking,
    /// Stop at the break, start a copy at the next work phase.
    PauseTracking,
    /// Take a provider break (needs "Use breaks").
    RecordAsBreak,
}

impl BreakBehavior {
    pub const ALL: [Self; 3] = [Self::KeepTracking, Self::PauseTracking, Self::RecordAsBreak];
}

impl fmt::Display for BreakBehavior {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::KeepTracking => "Keep tracking",
            Self::PauseTracking => "Pause tracking",
            Self::RecordAsBreak => "Record as break",
        })
    }
}

/// `[pomodoro]` in the settings file. Unreadable values fall back to their
/// type's default; durations are clamped to [`MINUTES`], the interval to
/// [`EVERY`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PomodoroSettings {
    pub enabled: bool,
    #[serde(deserialize_with = "crate::settings::lenient")]
    pub work_minutes: u32,
    #[serde(deserialize_with = "crate::settings::lenient")]
    pub short_break_minutes: u32,
    #[serde(deserialize_with = "crate::settings::lenient")]
    pub long_break_minutes: u32,
    /// A long break follows every this many work phases.
    #[serde(deserialize_with = "crate::settings::lenient")]
    pub long_break_every: u32,
    #[serde(deserialize_with = "crate::settings::lenient")]
    pub break_behavior: BreakBehavior,
}

impl Default for PomodoroSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            work_minutes: 25,
            short_break_minutes: 5,
            long_break_minutes: 15,
            long_break_every: 4,
            break_behavior: BreakBehavior::default(),
        }
    }
}

pub const MINUTES: std::ops::RangeInclusive<u32> = 1..=240;
pub const EVERY: std::ops::RangeInclusive<u32> = 1..=12;

impl PomodoroSettings {
    /// Minutes of a phase of `kind`.
    pub fn minutes(&self, kind: PhaseKind) -> u32 {
        let m = match kind {
            PhaseKind::Work => self.work_minutes,
            PhaseKind::ShortBreak => self.short_break_minutes,
            PhaseKind::LongBreak => self.long_break_minutes,
        };
        m.clamp(*MINUTES.start(), *MINUTES.end())
    }

    /// The setting for the minutes of `kind`.
    pub fn minutes_mut(&mut self, kind: PhaseKind) -> &mut u32 {
        match kind {
            PhaseKind::Work => &mut self.work_minutes,
            PhaseKind::ShortBreak => &mut self.short_break_minutes,
            PhaseKind::LongBreak => &mut self.long_break_minutes,
        }
    }

    fn length(&self, kind: PhaseKind) -> SignedDuration {
        SignedDuration::from_mins(i64::from(self.minutes(kind)))
    }

    pub fn every(&self) -> u32 {
        self.long_break_every.clamp(*EVERY.start(), *EVERY.end())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PhaseKind {
    Work,
    ShortBreak,
    LongBreak,
}

impl PhaseKind {
    pub fn is_break(self) -> bool {
        self != Self::Work
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Work => "Work",
            Self::ShortBreak => "Break",
            Self::LongBreak => "Long break",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Phase {
    pub kind: PhaseKind,
    /// The work phase's number in the cycle (1..=every); a break keeps the
    /// number of the work phase before it.
    pub number: u32,
    pub ends_at: Timestamp,
    /// Remaining time while idle froze the countdown.
    pub frozen: Option<SignedDuration>,
}

impl Phase {
    pub fn remaining(&self, now: Timestamp) -> SignedDuration {
        self.frozen
            .unwrap_or_else(|| self.ends_at.duration_since(now))
            .max(SignedDuration::ZERO)
    }

    /// "Work 1/4", "Break", "Long break".
    pub fn label(&self, every: u32) -> String {
        match self.kind {
            PhaseKind::Work => format!("Work {}/{every}", self.number.min(every)),
            kind => kind.name().to_owned(),
        }
    }
}

/// What a phase change means for tracking, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Track {
    /// A break began when the work phase ended at this time.
    BreakStarts(Timestamp),
    /// The next work phase began (now).
    WorkResumes,
}

/// A phase change: the new phase and what it means for tracking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub phase: Phase,
    /// Phases that ended (more than one after sleep).
    pub ended: u32,
    pub track: Vec<Track>,
}

/// The Pomodoro cycle; `Off` while no phase runs. On desktop it ends with
/// the app; on mobile it is kept in the [`crate::phone_state`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pomodoro {
    phase: Option<Phase>,
    /// The work entry "pause tracking" stopped, started again after the break.
    paused: Option<TimeEntry>,
    /// The start of the break "record as break" took, ended after the break.
    took_break: Option<Timestamp>,
}

/// How many phase ends are announced while the app does not run.
pub const UPCOMING: usize = 8;

impl Pomodoro {
    pub fn phase(&self) -> Option<&Phase> {
        self.phase.as_ref()
    }

    /// Starts the first work phase at `now`.
    pub fn start(&mut self, now: Timestamp, s: &PomodoroSettings) {
        *self = Self::default();
        self.phase = Some(Phase {
            kind: PhaseKind::Work,
            number: 1,
            ends_at: now + s.length(PhaseKind::Work),
            frozen: None,
        });
    }

    pub fn stop(&mut self) {
        *self = Self::default();
    }

    /// When the current phase ends; `None` when off or frozen.
    pub fn due(&self) -> Option<Timestamp> {
        self.phase
            .as_ref()
            .filter(|p| p.frozen.is_none())
            .map(|p| p.ends_at)
    }

    /// Ends the current phase now; the next one starts at once.
    pub fn skip(&mut self, now: Timestamp, s: &PomodoroSettings) -> Option<Change> {
        let phase = self.phase.as_mut()?;
        phase.ends_at = now;
        phase.frozen = None;
        self.advance(now, s)
    }

    /// Moves to the phase current at `now` (several after sleep); each
    /// phase starts when the one before ends.
    pub fn advance(&mut self, now: Timestamp, s: &PomodoroSettings) -> Option<Change> {
        let first = self.phase?;
        let mut phase = first;
        let mut ended = 0;
        while phase.frozen.is_none() && phase.ends_at <= now {
            ended += 1;
            let (kind, number) = match phase.kind {
                // `>=`: the interval may have shrunk during the cycle.
                PhaseKind::Work if phase.number >= s.every() => {
                    (PhaseKind::LongBreak, phase.number)
                }
                PhaseKind::Work => (PhaseKind::ShortBreak, phase.number),
                _ if phase.number >= s.every() => (PhaseKind::Work, 1),
                _ => (PhaseKind::Work, phase.number + 1),
            };
            phase = Phase {
                kind,
                number,
                ends_at: phase.ends_at + s.length(kind),
                frozen: None,
            };
        }
        if ended == 0 {
            return None;
        }
        self.phase = Some(phase);
        // Phases alternate: leaving work starts a break where it ended (a
        // skip moved that to now); arriving in work ends it. Break to break
        // (a whole work phase passed): still on break.
        let track = (!first.kind.is_break())
            .then_some(Track::BreakStarts(first.ends_at))
            .into_iter()
            .chain((!phase.kind.is_break()).then_some(Track::WorkResumes))
            .collect();
        Some(Change {
            phase,
            ended,
            track,
        })
    }

    /// The next [`UPCOMING`] phase ends after `after` with their notices, for
    /// a phone, which announces them while the app does not run.
    pub fn upcoming(&self, after: Timestamp, s: &PomodoroSettings) -> Vec<(Timestamp, Notice)> {
        let mut cycle = self.clone();
        std::iter::from_fn(|| {
            let due = cycle.due()?;
            Some((due, notice(&cycle.advance(due, s)?, s)))
        })
        .skip_while(|(due, _)| *due <= after)
        .take(UPCOMING)
        .collect()
    }

    /// Idle since `since` during a work phase: the countdown stops there,
    /// or at the phase start when the user was away before it began.
    pub fn freeze(&mut self, since: Timestamp, s: &PomodoroSettings) {
        if let Some(p) = self
            .phase
            .as_mut()
            .filter(|p| p.kind == PhaseKind::Work && p.frozen.is_none())
        {
            let left = p.ends_at.duration_since(since);
            p.frozen = Some(left.clamp(SignedDuration::ZERO, s.length(PhaseKind::Work)));
        }
    }

    /// Back at `now`: the countdown continues with what was left.
    pub fn resume(&mut self, now: Timestamp) {
        if let Some(p) = self.phase.as_mut()
            && let Some(left) = p.frozen.take()
        {
            p.ends_at = now + left;
        }
    }

    /// The commands for `change` with `behavior`; `break_type` is the type
    /// "record as break" uses (`None` when breaks are not in use: tracking
    /// is kept).
    pub fn commands(
        &mut self,
        change: &Change,
        behavior: BreakBehavior,
        running: Option<&TimeEntry>,
        break_type: Option<&str>,
    ) -> Vec<Command> {
        // What runs as the commands so far take effect.
        let mut working = running.filter(|e| !e.is_break());
        let mut ours = running.is_some_and(|e| self.took(e));
        let other_break = running.is_some_and(|e| e.is_break() && !self.took(e));
        let mut out = Vec::new();
        for track in &change.track {
            match (*track, behavior, break_type) {
                (Track::BreakStarts(at), BreakBehavior::PauseTracking, _) => {
                    if let Some(work) = working.take() {
                        out.push(Command::Stop { end: Some(at) });
                        self.paused = Some(work.clone());
                    }
                }
                (Track::BreakStarts(at), BreakBehavior::RecordAsBreak, Some(name)) => {
                    if working.take().is_some() {
                        out.push(Command::TakeBreak {
                            break_type: name.to_owned(),
                            at: Some(at),
                        });
                        self.took_break = Some(at);
                        ours = true;
                    }
                }
                (Track::BreakStarts(_), ..) => {}
                // Undo what the break did, whatever the settings are now.
                (Track::WorkResumes, ..) => {
                    if self.took_break.take().is_some() && ours {
                        out.push(Command::EndBreak { at: None });
                        ours = false;
                    }
                    // Something started meanwhile wins over the copy.
                    if let Some(work) = self.paused.take()
                        && working.is_none()
                        && !ours
                        && !other_break
                    {
                        out.push(Command::Start {
                            request: StartRequest::again(&work),
                            mode: None,
                        });
                    }
                }
            }
        }
        out
    }

    /// Idle detection took over the work entry: no copy of the paused one
    /// starts when work resumes.
    pub fn forget_paused(&mut self) {
        self.paused = None;
    }

    /// `entry` is the break "record as break" took (the store may round the
    /// start it was given).
    fn took(&self, entry: &TimeEntry) -> bool {
        entry.is_break()
            && self.took_break.is_some_and(|at| {
                entry.start.duration_since(at).abs() < SignedDuration::from_secs(1)
            })
    }
}

/// The phase-end notification: the next phase and its length.
pub fn notice(change: &Change, s: &PomodoroSettings) -> Notice {
    let kind = change.phase.kind;
    let title = format!("{} — {} min", kind.name(), s.minutes(kind));
    let body = if change.ended > 1 {
        format!("{} phases ended while you were away.", change.ended)
    } else if kind.is_break() {
        format!(
            "Work {}/{} done.",
            change.phase.number.min(s.every()),
            s.every()
        )
    } else {
        "The break is over.".to_owned()
    };
    Notice { title, body }
}

#[cfg(test)]
mod tests;
