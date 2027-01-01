//! App updates: when to check, what the update window shows, and the steps
//! from "Install and restart" to quitting. The work is behind [`Updates`].

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use futures::{SinkExt, Stream};
use iced::Task;
use jiff::{SignedDuration, Timestamp};
use tt_core::update::Offer;
use tt_platform::update::{AfterQuit, InstallKind, Installed};

use super::{App, Effect, Lifecycle, Message, TrayState, WindowKind, WindowState};
use crate::tray::UpdateItem;
use crate::ui;
use crate::ui::update::{Msg, Phase};

/// From the start of the app to the first automatic check.
pub const FIRST_CHECK: Duration = Duration::from_secs(30);
/// How often to look whether a check is due. Timers stand still while a
/// laptop sleeps, so this is not [`CHECK_EVERY`] itself.
const LOOK_EVERY: Duration = Duration::from_hours(1);
/// Between automatic checks: a day, less a little, as the tick after 24 hours
/// comes just before the last answer is a day old.
const CHECK_EVERY: SignedDuration = SignedDuration::from_mins(24 * 60 - 30);

/// A newer version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    pub offer: Offer,
    /// How this copy was installed.
    pub kind: InstallKind,
}

/// The answer to a check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Checked {
    Newer(Update),
    UpToDate,
    /// The package was upgraded; this is still the old program.
    Replaced,
    /// A development build, or one without an update key.
    Unavailable,
}

/// Errors are texts for the user.
pub trait Updates: Send + Sync {
    fn check(&self) -> BoxFuture<'static, Result<Checked, String>>;
    /// The verified installer; `progress` gets percents.
    fn download(
        &self,
        update: Update,
        progress: Box<dyn FnMut(u8) + Send>,
    ) -> BoxFuture<'static, Result<PathBuf, String>>;
    fn install(
        &self,
        kind: InstallKind,
        file: PathBuf,
    ) -> BoxFuture<'static, Result<Installed, String>>;
}

/// The app's update state.
#[derive(Default)]
pub(super) struct State {
    /// `None` on mobile.
    updates: Option<Arc<dyn Updates>>,
    /// What the update window shows.
    pub(super) phase: Phase,
    /// A newer version that was not skipped, for the tray menu.
    available: Option<Update>,
    checking: bool,
    /// The last check that got an answer.
    pub(super) checked: Option<Timestamp>,
    /// Stops the running download.
    pub(super) download: Option<iced::task::Handle>,
    pub(super) after_quit: Option<AfterQuit>,
}

impl State {
    pub(super) fn new(updates: Option<Arc<dyn Updates>>) -> Self {
        Self {
            updates,
            ..Self::default()
        }
    }

    pub(super) fn is_offered(&self) -> bool {
        self.updates.is_some()
    }

    pub(super) fn tray_item(&self) -> UpdateItem {
        match &self.available {
            _ if !self.is_offered() => UpdateItem::Hidden,
            Some(update) => UpdateItem::Install(update.offer.version),
            None => UpdateItem::Check,
        }
    }

    /// An automatic check is due. A clock set back does not delay it.
    fn is_due(&self, now: Timestamp) -> bool {
        self.checked.is_none_or(|last| {
            !(SignedDuration::ZERO..CHECK_EVERY).contains(&now.duration_since(last))
        })
    }

    fn check(&mut self) -> Vec<Effect> {
        if std::mem::replace(&mut self.checking, true) {
            return vec![];
        }
        vec![Effect::CheckForUpdates]
    }

    pub(super) fn check_task(&self) -> Task<Message> {
        match &self.updates {
            Some(updates) => Task::perform(updates.check(), |checked| {
                Message::UpdateChecked(Box::new(checked))
            }),
            None => Task::none(),
        }
    }

    pub(super) fn download_task(&mut self, update: Update) -> Task<Message> {
        let Some(updates) = self.updates.clone() else {
            return Task::none();
        };
        let messages = iced::stream::channel(16, async move |mut messages| {
            let mut sender = messages.clone();
            // A full channel drops a percent, not the result.
            let progress = move |percent| {
                let _ = sender.try_send(Message::UpdateProgress(percent));
            };
            let file = updates.download(update, Box::new(progress)).await;
            let _ = messages.send(Message::UpdateDownloaded(file)).await;
        });
        let (task, handle) = Task::stream(messages).abortable();
        self.download = Some(handle);
        task
    }

    pub(super) fn install_task(&self, kind: InstallKind, file: PathBuf) -> Task<Message> {
        match &self.updates {
            Some(updates) => Task::perform(updates.install(kind, file), Message::UpdateInstalled),
            None => Task::none(),
        }
    }

    /// The update window closed: a download stops; an install that already
    /// began goes on.
    pub(super) fn leave(&mut self) {
        if let Some(download) = self.download.take() {
            download.abort();
        }
        if !matches!(self.phase, Phase::Installing(_)) {
            self.phase = Phase::default();
        }
    }

    /// What to start as the last thing before the process ends.
    pub(super) fn after_quit(&mut self) -> Option<Effect> {
        self.after_quit.take().map(Effect::StartAfterQuit)
    }
}

/// Fires [`FIRST_CHECK`] after the start, then every [`LOOK_EVERY`].
pub(super) fn ticks() -> impl Stream<Item = Message> {
    futures::stream::unfold(FIRST_CHECK, |wait| async move {
        tokio::time::sleep(wait).await;
        Some((Message::UpdateTick, LOOK_EVERY))
    })
}

impl App {
    /// Automatic checks run.
    pub(super) fn checks_for_updates(&self) -> bool {
        self.update.is_offered()
            && self.settings.auto_update_check
            && self.lifecycle == Lifecycle::Running
    }

    pub(super) fn on_update_tick(&mut self) -> Vec<Effect> {
        // A tick may be queued when checks are switched off.
        let busy = self.update.phase.is_busy();
        if self.checks_for_updates() && !busy && self.update.is_due(Timestamp::now()) {
            self.update.check()
        } else {
            vec![]
        }
    }

    /// "Check for Updates…": shows the window, with the result once there is
    /// one. An update under way stays.
    pub(super) fn check_for_updates(&mut self) -> Vec<Effect> {
        if !self.update.is_offered() || self.lifecycle != Lifecycle::Running {
            return vec![];
        }
        let mut effects = vec![];
        if !self.update.phase.is_busy() {
            self.update.phase = Phase::Checking;
            effects = self.update.check();
        }
        effects.extend(self.show(WindowKind::Update));
        effects
    }

    /// "Update to …" in the tray menu.
    pub(super) fn show_update(&mut self) -> Vec<Effect> {
        match &self.update.available {
            Some(update) if !self.update.phase.is_busy() => {
                self.update.phase = Phase::Offer(update.clone());
                self.show(WindowKind::Update)
            }
            _ => self.check_for_updates(),
        }
    }

    pub(super) fn on_update_checked(&mut self, checked: Result<Checked, String>) -> Vec<Effect> {
        self.update.checking = false;
        // The window waits for this answer (or shows an older offer).
        let waiting = self.windows.update != WindowState::Closed
            && matches!(self.update.phase, Phase::Checking | Phase::Offer(_));
        // The cause was logged where it happened.
        let checked = match checked {
            Ok(checked) => checked,
            Err(e) => {
                if waiting && self.update.phase == Phase::Checking {
                    self.update.phase = Phase::CheckFailed(e);
                }
                return vec![];
            }
        };
        let (available, phase) = match checked {
            Checked::Newer(update) => (Some(update.clone()), Phase::Offer(update)),
            Checked::UpToDate => (None, Phase::UpToDate),
            Checked::Replaced => (None, Phase::Replaced),
            Checked::Unavailable => (None, Phase::Unavailable),
        };
        tracing::info!(newer = ?available.as_ref().map(|u| u.offer.version), "checked for updates");
        self.update.checked = Some(Timestamp::now());
        let skipped = self.settings.skipped_version;
        self.update.available = available.filter(|u| skipped != Some(u.offer.version));
        self.refresh_tray();
        let other_offer = match (&self.update.phase, &self.update.available) {
            (Phase::Offer(shown), Some(found)) => shown.offer.version != found.offer.version,
            _ => false,
        };
        if waiting && !other_offer {
            self.update.phase = phase;
            return vec![];
        }
        let Some(update) = &self.update.available else {
            return vec![];
        };
        if self.update.phase.is_busy() || self.lifecycle != Lifecycle::Running {
            return vec![];
        }
        let in_menu = !matches!(self.tray, TrayState::Absent(_));
        let mut effects = vec![ui::update::notice(update.offer.version, in_menu).into()];
        if !in_menu {
            self.update.phase = phase;
            effects.extend(self.show(WindowKind::Update));
        } else if matches!(
            self.update.phase,
            Phase::UpToDate | Phase::CheckFailed(_) | Phase::Replaced | Phase::Offer(_)
        ) {
            // A window left open since an earlier check.
            self.update.phase = phase;
        }
        effects
    }

    pub(super) fn on_update(&mut self, msg: Msg) -> Vec<Effect> {
        match (msg, &self.update.phase) {
            (Msg::Install, Phase::Offer(update)) if !update.kind.is_package() => {
                let update = update.clone();
                self.update.phase = Phase::Downloading(update.clone(), 0);
                vec![Effect::DownloadUpdate(update)]
            }
            (Msg::OpenPage, Phase::Offer(update)) => {
                let mut effects = vec![Effect::OpenUrl(update.offer.notes_url.clone())];
                effects.extend(self.close_kind(WindowKind::Update));
                effects
            }
            (Msg::Skip, Phase::Offer(update)) => {
                self.settings.skipped_version = Some(update.offer.version);
                self.save_settings();
                self.update.available = None;
                self.refresh_tray();
                self.close_kind(WindowKind::Update)
            }
            _ => vec![],
        }
    }

    pub(super) fn on_update_progress(&mut self, percent: u8) {
        if let Phase::Downloading(_, shown) = &mut self.update.phase {
            *shown = percent;
        }
    }

    pub(super) fn on_update_downloaded(&mut self, file: Result<PathBuf, String>) -> Vec<Effect> {
        let Phase::Downloading(update, _) = &self.update.phase else {
            return vec![];
        };
        let (version, kind) = (update.offer.version, update.kind.clone());
        self.update.download = None;
        match file {
            Ok(file) => {
                self.update.phase = Phase::Installing(version);
                vec![Effect::InstallUpdate(kind, file)]
            }
            Err(e) => {
                self.update.phase = Phase::Failed(e);
                vec![]
            }
        }
    }

    /// Quits for an installed update, but not while an entry stopped for time
    /// away may still come back: the restart would forget it.
    pub(super) fn restart_if_ready(&mut self) -> Vec<Effect> {
        if self.update.after_quit.is_none()
            || self.lifecycle != Lifecycle::Running
            || self.idle.is_pending()
        {
            return vec![];
        }
        tracing::info!("restarting for the update");
        let mut effects = vec![];
        // An entry that just came back is not in the snapshot yet, so `quit`
        // would not record that Stint ran until now.
        if self.core_state.running.is_none()
            && let Some(file) = &self.idle_tick_file
        {
            effects.push(Effect::RecordTick(file.clone(), Timestamp::now()));
        }
        effects.extend(self.quit());
        effects
    }

    pub(super) fn on_update_installed(
        &mut self,
        installed: Result<Installed, String>,
    ) -> Vec<Effect> {
        // The user quit meanwhile: the new version waits for the next start.
        if self.lifecycle != Lifecycle::Running {
            return vec![];
        }
        self.update.phase = match installed {
            Ok(Installed::Quit(after_quit)) => {
                tracing::info!("update ready");
                self.update.after_quit = Some(after_quit);
                return vec![];
            }
            Ok(Installed::OpenedImage) => Phase::OpenedImage,
            Err(e) => Phase::Failed(e),
        };
        // It may have been closed meanwhile.
        self.show(WindowKind::Update)
    }
}
