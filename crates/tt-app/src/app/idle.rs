//! Idle detection in the app: OS readings and session events go into the
//! core idle machine; its outputs become core commands, notifications and
//! the return prompt.

use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::Stream;
use jiff::{SignedDuration, Timestamp};
use tt_core::idle::{self, Answer, Context, Output};
use tt_core::settings::Settings;
use tt_core::worker::{AppState, Change, Command};
use tt_platform::idle::{IdleSource, SessionEvent};

use super::{App, Effect, Message, WindowKind, WindowState};
use crate::ui::idle_prompt::{self, Prompt};
use crate::{status, tray};

/// The idle source, opened once and read by the poll subscription.
#[derive(Clone)]
pub struct SharedSource(Arc<Mutex<Box<dyn IdleSource>>>);

impl SharedSource {
    pub fn new(source: Box<dyn IdleSource>) -> Self {
        Self(Arc::new(Mutex::new(source)))
    }

    fn read(&self) -> Result<Duration, String> {
        self.0.lock().unwrap().idle_time()
    }
}

impl std::fmt::Debug for SharedSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0.lock().map_or("idle source", |s| s.name()))
    }
}

/// Identity, so a subscription keyed by it restarts only for a new source.
impl PartialEq for SharedSource {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for SharedSource {}

impl Hash for SharedSource {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::ptr::hash(Arc::as_ptr(&self.0).cast::<()>(), state);
    }
}

/// Opens the platform source (blocking: connects to X11, D-Bus or Wayland).
pub(super) async fn open_source(threshold: Duration) -> Result<SharedSource, String> {
    tokio::task::spawn_blocking(move || tt_platform::idle::idle_source(threshold))
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
        .map(SharedSource::new)
}

/// The tick file is rewritten at most this often; restarts tolerate the lag.
const TICK_EVERY: SignedDuration = SignedDuration::from_mins(2);

fn context<'a>(core: &'a AppState, settings: &'a Settings) -> Context<'a> {
    let idle_break = settings
        .idle
        .record_as_break
        .then(|| super::break_type_in_use(core, settings))
        .flatten();
    Context {
        running: core.running.as_ref(),
        settings: &settings.idle,
        backdated_start: core.capabilities.backdated_start,
        idle_break,
    }
}

impl App {
    pub(super) fn idle_threshold(&self) -> Duration {
        self.settings.idle.threshold().unsigned_abs()
    }

    /// How often to read idle time now; `None` = no polling.
    pub(super) fn idle_poll_interval(&self) -> Option<Duration> {
        self.idle_source.as_ref()?.as_ref().ok()?;
        self.idle
            .poll_interval(&context(&self.core_state, &self.settings), self.now)
    }

    pub(super) fn idle_unavailable(&self) -> Option<&str> {
        self.idle_source
            .as_ref()?
            .as_ref()
            .err()
            .map(String::as_str)
    }

    pub(super) fn on_idle_source(&mut self, opened: Result<SharedSource, String>) -> Vec<Effect> {
        match &opened {
            Ok(source) => tracing::info!(?source, "idle source"),
            Err(reason) => tracing::warn!(%reason, "idle detection unavailable"),
        }
        self.idle_source = Some(opened);
        vec![]
    }

    pub(super) fn on_idle_read(
        &mut self,
        at: Timestamp,
        read: Result<Duration, String>,
    ) -> Vec<Effect> {
        let idle = match read {
            Ok(idle) => idle,
            Err(e) => {
                tracing::warn!(error = %e, "reading idle time failed");
                return vec![];
            }
        };
        self.now = at;
        let outputs = self
            .idle
            .poll(at, idle, &context(&self.core_state, &self.settings));
        let mut effects = self.apply_idle(outputs);
        if self.core_state.running.is_some()
            && let Some(file) = &self.idle_tick_file
            && self
                .tick_written
                .is_none_or(|last| at.duration_since(last) >= TICK_EVERY)
        {
            self.tick_written = Some(at);
            effects.push(Effect::RecordTick(file.clone(), at));
        }
        effects
    }

    /// A core snapshot: refresh the prompt's selectors; an entry started
    /// elsewhere replaces a pending decision (the prompt closes).
    pub(super) fn idle_on_snapshot(&mut self) -> Vec<Effect> {
        if let Some(prompt) = &mut self.idle_prompt {
            prompt.refresh(&self.core_state);
        }
        let ctx = context(&self.core_state, &self.settings);
        if !self.idle.entry_started_elsewhere(&ctx) {
            return vec![];
        }
        tracing::info!("an entry started elsewhere; idle prompt dropped");
        self.idle_prompt = None;
        match self.windows.idle {
            WindowState::Open(id) => self.close_window(id),
            _ => vec![],
        }
    }

    pub(super) fn on_session(&mut self, event: SessionEvent, at: Timestamp) -> Vec<Effect> {
        let event = match event {
            SessionEvent::Sleep => idle::SessionEvent::Sleep,
            SessionEvent::Wake => idle::SessionEvent::Wake,
            SessionEvent::Lock => idle::SessionEvent::Lock,
            SessionEvent::Unlock => idle::SessionEvent::Unlock,
        };
        tracing::info!(?event, %at, "session event");
        let outputs = self
            .idle
            .session(event, at, &context(&self.core_state, &self.settings));
        let mut effects = self.apply_idle(outputs);
        // Phases that ended during sleep: one change and notification now.
        if event == idle::SessionEvent::Wake {
            effects.extend(self.pomodoro_due());
        }
        effects
    }

    pub(super) fn on_idle_prompt(&mut self, msg: idle_prompt::Msg) -> Vec<Effect> {
        let Some(prompt) = &mut self.idle_prompt else {
            return vec![];
        };
        let was_assigning = prompt.assigning();
        if let Some(answer) = prompt.update(msg, &self.core_state) {
            return self.answer_idle(answer);
        }
        // The selectors opened: the window grows to fit them.
        match self.windows.idle {
            WindowState::Open(id) if prompt.assigning() && !was_assigning => {
                vec![Effect::ResizeWindow(id, idle_prompt::size(true))]
            }
            _ => vec![],
        }
    }

    pub(super) fn answer_idle(&mut self, answer: Answer) -> Vec<Effect> {
        tracing::info!(?answer, "idle prompt answered");
        self.idle_prompt = None;
        let outputs = self.idle.answer(
            answer,
            Timestamp::now(),
            &context(&self.core_state, &self.settings),
        );
        let mut effects = self.apply_idle(outputs);
        if let WindowState::Open(id) = self.windows.idle {
            effects.extend(self.close_window(id));
        }
        effects
    }

    /// Turns machine outputs into commands and effects.
    fn apply_idle(&mut self, outputs: Vec<Output>) -> Vec<Effect> {
        self.pomodoro_follow_idle();
        if outputs.is_empty() {
            return vec![];
        }
        let mut effects = Vec::new();
        for output in outputs {
            tracing::info!(?output, "idle action");
            match output {
                Output::StopAt(end) => self.send(Command::Stop { end: Some(end) }),
                Output::Start(request) => self.send(Command::Start {
                    request,
                    mode: None,
                }),
                Output::Create(entry) => {
                    self.send(Command::Change(Change::New { entry, mode: None }));
                }
                Output::TakeBreak { break_type, at } => self.send(Command::TakeBreak {
                    break_type,
                    at: Some(at),
                }),
                Output::EndBreak { at } => self.send(Command::EndBreak { at }),
                Output::DiscardBreak(id) => self.send(Command::Change(Change::Delete(id))),
                Output::ShowPrompt(period) => {
                    effects.push(Effect::Notify {
                        title: idle_prompt::away_text(&period, self.options.time_format),
                        body: format!(
                            "{} was stopped. Resume, keep or assign the time.",
                            idle_prompt::stopped_name(&period.entry)
                        ),
                    });
                    self.idle_prompt = Some(Prompt::new(period, &self.core_state));
                    effects.extend(self.show(WindowKind::Idle));
                }
            }
        }
        self.refresh_status();
        effects
    }

    /// Paused by idle detection: what the tray shows.
    pub(super) fn idle_paused(&self) -> Option<status::Paused> {
        self.idle.paused().map(|(entry, since)| status::Paused {
            name: tray::entry_name(entry).map(str::to_owned),
            elapsed: since.duration_since(entry.start),
        })
    }
}

/// Reads `source` every `every`.
pub(super) fn polls(source: SharedSource, every: Duration) -> impl Stream<Item = Message> {
    futures::stream::unfold(source, move |source| async move {
        tokio::time::sleep(every).await;
        // Local IPC at most (X11, D-Bus); not worth a thread hop.
        let read = source.read();
        Some((Message::IdleRead(Timestamp::now(), read), source))
    })
}

/// Reads the tick a previous run left (see [`Effect::RecordTick`]).
pub fn read_tick(file: &std::path::Path) -> Option<Timestamp> {
    std::fs::read_to_string(file).ok()?.trim().parse().ok()
}

pub(super) async fn record_tick(file: std::path::PathBuf, at: Timestamp) {
    let write = tokio::task::spawn_blocking(move || std::fs::write(file, at.to_string()));
    if let Ok(Err(e)) = write.await {
        tracing::warn!(error = %e, "recording the idle tick failed");
    }
}

pub(super) async fn notify(title: String, body: String) {
    let _ = tokio::task::spawn_blocking(move || {
        tt_platform::notify::show(crate::ui::APP_NAME, &title, &body);
    })
    .await;
}
