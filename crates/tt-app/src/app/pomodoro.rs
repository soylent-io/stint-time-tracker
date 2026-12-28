//! Pomodoro in the app: controls and settings, the phase-end timer, the
//! link to idle detection, and the commands each phase change sends.

use jiff::{SignedDuration, Timestamp};
use tt_core::pomodoro::{self, Change, Phase, Track};

use super::{App, Effect, break_type_in_use};
use crate::ui::pomodoro::Msg;

/// A phase end noticed this much later was slept through.
const LATE: SignedDuration = SignedDuration::from_mins(1);

impl App {
    pub(super) fn on_pomodoro(&mut self, msg: Msg) -> Vec<Effect> {
        let now = Timestamp::now();
        self.now = now;
        let s = &mut self.settings.pomodoro;
        match msg {
            Msg::Start if self.core_state.running.is_some() => {
                return self.start_pomodoro();
            }
            // Nothing runs: pick what to work on first.
            Msg::Start => return self.open_start(),
            Msg::Skip => {
                if let Some(change) = self.pomodoro.skip(now, s) {
                    self.pomodoro_track(&change, false);
                }
            }
            Msg::Stop => self.pomodoro.stop(),
            Msg::Enabled(on) => {
                s.enabled = on;
                if !on {
                    self.pomodoro.stop();
                }
                self.save_settings();
            }
            // Settings that change neither the phase nor the menu.
            Msg::Minutes(kind, m) => *s.minutes_mut(kind) = m,
            Msg::Every(n) => s.long_break_every = n,
            Msg::Behavior(b) => s.break_behavior = b,
        }
        match msg {
            Msg::Minutes(..) | Msg::Every(_) | Msg::Behavior(_) => self.save_settings(),
            _ => self.refresh_tray(),
        }
        vec![]
    }

    /// Starts the cycle with the running entry, or the one just started.
    pub(super) fn start_pomodoro(&mut self) -> Vec<Effect> {
        self.pomodoro.start(self.now, &self.settings.pomodoro);
        self.refresh_tray();
        self.ask_notifications()
    }

    /// The phase timer fired, or the computer woke: move on, notify once,
    /// adjust tracking.
    pub(super) fn pomodoro_due(&mut self) -> Vec<Effect> {
        if !self.may_act() {
            return vec![];
        }
        let now = Timestamp::now();
        self.now = now;
        let Some(due) = self.pomodoro.due() else {
            return vec![];
        };
        let away = self.passed_away(due);
        let late = away || now.duration_since(due) > LATE;
        let Some(change) = self.pomodoro.advance(now, &self.settings.pomodoro) else {
            return vec![];
        };
        self.pomodoro_track(&change, late);
        self.refresh_tray();
        if away {
            return vec![];
        }
        vec![pomodoro::notice(&change, &self.settings.pomodoro).into()]
    }

    /// Sends what the break behavior asks for at this phase change. The
    /// work entry is left alone at a break that began while asleep (`late`)
    /// or while idle detection waits for the user: idle detection owns it
    /// then. What an earlier break did is still undone.
    fn pomodoro_track(&mut self, change: &Change, late: bool) {
        let idle_waits = self.idle_prompt.is_some() || self.idle.paused().is_some();
        let mut change = change.clone();
        if late || idle_waits {
            change.track.retain(|t| *t == Track::WorkResumes);
        }
        if idle_waits {
            self.pomodoro.forget_paused();
        }
        let commands = self.pomodoro.commands(
            &change,
            self.settings.pomodoro.break_behavior,
            self.core_state.running.as_ref(),
            break_type_in_use(&self.core_state, &self.settings),
        );
        for command in commands {
            self.send(command);
        }
    }

    /// Idle detection reports the user away (inactivity or lock): the work
    /// countdown waits; back: it continues.
    pub(super) fn pomodoro_follow_idle(&mut self) {
        match self.idle.away() {
            Some(since) => self.pomodoro.freeze(since, &self.settings.pomodoro),
            None => self.pomodoro.resume(Timestamp::now()),
        }
    }

    /// The current phase and long-break interval while Pomodoro is on.
    pub(super) fn pomodoro_view(&self) -> Option<(Option<&Phase>, u32)> {
        let s = &self.settings.pomodoro;
        s.enabled.then(|| (self.pomodoro.phase(), s.every()))
    }
}
