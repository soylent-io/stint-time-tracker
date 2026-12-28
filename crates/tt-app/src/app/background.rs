//! iOS and Android: leaving the app and coming back. The system suspends the
//! app soon after and may end it, so notices are scheduled with the system
//! and the Pomodoro is kept in a file.

use std::path::PathBuf;
use std::time::Duration;

use jiff::Timestamp;
use tt_core::Notice;
use tt_core::os::Os;
use tt_core::phone_state::PhoneState;
use tt_core::pomodoro::Pomodoro;
use tt_core::worker::Command;
use tt_platform::background::ExtraTime;
use tt_platform::notify::{Later, Permission};

use super::{App, Effect, Message, WindowState};

enum Screen {
    /// Shown since then; the system announced what was due before.
    Shown(Timestamp),
    /// Left the screen then.
    Away(Timestamp),
}

pub(super) struct Background {
    screen: Screen,
    /// The notices given to the system.
    scheduled: Vec<(Timestamp, Notice)>,
    file: Option<PathBuf>,
    /// What `file` holds, or is to hold when `dirty`.
    saved: PhoneState,
    dirty: bool,
    pub(super) notifications: Permission,
    pub(super) extra_time: Option<ExtraTime>,
}

impl Background {
    pub(super) fn new(file: Option<PathBuf>) -> Self {
        Self {
            screen: Screen::Shown(Timestamp::now()),
            scheduled: vec![],
            saved: file.as_deref().map_or_default(PhoneState::load),
            dirty: false,
            file,
            // Until known: neither ask nor warn.
            notifications: Permission::Granted,
            extra_time: None,
        }
    }

    /// The Pomodoro of the run before.
    pub(super) fn pomodoro(&self) -> Pomodoro {
        self.saved.pomodoro.clone()
    }

    pub(super) fn is_suspended(&self) -> bool {
        matches!(self.screen, Screen::Away(_))
    }

    pub(super) fn save(&self) {
        if let Some(file) = &self.file
            && let Err(e) = self.saved.save(file)
        {
            tracing::warn!(error = %e, "saving the phone state failed");
        }
    }
}

impl App {
    /// The main window is open and, on mobile, on the screen.
    pub(super) fn main_shown(&self) -> bool {
        matches!(self.windows.main, WindowState::Open(_)) && !self.background.is_suspended()
    }

    /// The run before may have left notices behind.
    pub(super) fn on_phone_start(&mut self) -> Vec<Effect> {
        if !self.os.is_mobile() {
            return vec![];
        }
        if !self.settings.pomodoro.enabled {
            self.pomodoro.stop();
        }
        vec![Effect::ScheduleNotices(vec![]), self.check_notifications()]
    }

    pub(super) fn on_suspended(&mut self) -> Vec<Effect> {
        // A phase that ended just now is announced here, not by the system.
        let mut effects = self.pomodoro_due();
        self.background.screen = Screen::Away(Timestamp::now());
        if self.core.is_some() {
            self.send(Command::Suspended);
            effects.push(Effect::ExtraTime(true));
        }
        effects
    }

    pub(super) fn on_resumed(&mut self) -> Vec<Effect> {
        self.background.screen = Screen::Shown(Timestamp::now());
        self.on_main_shown();
        let mut effects = vec![Effect::ExtraTime(false)];
        effects.extend(self.pomodoro_due());
        if self.os == Os::Ios {
            // iOS reports no focus when the app returns.
            effects.extend(self.handle(Message::WindowFocused));
        }
        effects
    }

    /// On mobile `at` was before the app came to the screen.
    pub(super) fn passed_away(&self, at: Timestamp) -> bool {
        self.os.is_mobile() && matches!(self.background.screen, Screen::Shown(since) if at < since)
    }

    /// Phases may change and notices show: the app is not suspended and
    /// knows what runs.
    pub(super) fn may_act(&self) -> bool {
        !self.background.is_suspended() && self.snapshots > 0
    }

    /// After every message: save a changed Pomodoro, and while the app is
    /// away tell the system what to announce.
    pub(super) fn background_effects(&mut self) -> Vec<Effect> {
        if !self.os.is_mobile() {
            return vec![];
        }
        let notices = match self.background.screen {
            Screen::Shown(_) => vec![],
            Screen::Away(since) => self.upcoming_notices(since),
        };
        let background = &mut self.background;
        let mut effects = vec![];
        if background.scheduled != notices {
            background.scheduled.clone_from(&notices);
            effects.push(Effect::ScheduleNotices(notices));
        }
        if background.saved.pomodoro != self.pomodoro {
            background.saved.pomodoro.clone_from(&self.pomodoro);
            background.dirty = true;
        }
        if std::mem::take(&mut background.dirty) && background.file.is_some() {
            effects.push(Effect::SavePhoneState);
        }
        effects
    }

    /// Phase ends and the end of a planned break after `since`.
    fn upcoming_notices(&self, since: Timestamp) -> Vec<(Timestamp, Notice)> {
        self.pomodoro
            .upcoming(since, &self.settings.pomodoro)
            .into_iter()
            .chain(self.break_notice().filter(|(due, _)| *due > since))
            .collect()
    }

    pub(super) fn check_notifications(&self) -> Effect {
        Effect::CheckNotifications {
            asked: self.background.saved.asked_notifications,
        }
    }

    /// Asks for the permission, once.
    pub(super) fn ask_notifications(&mut self) -> Vec<Effect> {
        if self.background.notifications != Permission::Unasked {
            return vec![];
        }
        self.background.notifications = Permission::Denied;
        self.background.saved.asked_notifications = true;
        self.background.dirty = true;
        vec![Effect::AskNotifications]
    }

    /// The user takes a break with a planned end.
    pub(super) fn ask_for_break(&mut self, command: &Command) -> Vec<Effect> {
        let types = &self.core_state.catalog.break_types;
        match command {
            Command::TakeBreak { break_type, .. }
                if tt_core::breaks::planned_for(break_type, types).is_some() =>
            {
                self.ask_notifications()
            }
            _ => vec![],
        }
    }
}

/// `notices` as the system takes them; those due by `now` are left out.
pub(super) fn later(notices: Vec<(Timestamp, Notice)>, now: Timestamp) -> Vec<Later> {
    notices
        .into_iter()
        .filter_map(|(due, notice)| {
            let after = Duration::try_from(due.duration_since(now)).ok()?;
            (!after.is_zero()).then_some(Later {
                after,
                title: notice.title,
                body: notice.body,
            })
        })
        .collect()
}

pub(super) async fn permission(read: impl FnOnce() -> Permission + Send + 'static) -> Permission {
    tokio::task::spawn_blocking(read)
        .await
        .unwrap_or(Permission::Granted)
}
