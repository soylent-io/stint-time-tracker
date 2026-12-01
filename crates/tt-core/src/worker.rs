//! Core worker: a long-lived stream that owns background work.
//!
//! The UI receives [`Event::Ready`] with a command sender, then sends [`Command`]s
//! and receives [`Event`]s. Commands are handled in order, so everything sent
//! before [`Command::Quit`] has finished when [`Event::Stopped`] arrives.

use futures::Stream;
use tokio::sync::mpsc;

use crate::settings::{Settings, SettingsStore};

/// UI → core requests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Liveness probe; answered with a [`Event::State`] snapshot.
    Ping,
    /// Persist the settings.
    SaveSettings(Settings),
    /// Finish pending work and stop.
    Quit,
}

/// Snapshot of core state for the UI.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppState {
    /// Number of pings handled so far.
    pub pings: u64,
}

/// Core → UI events.
#[derive(Debug, Clone)]
pub enum Event {
    Ready(mpsc::UnboundedSender<Command>),
    State(AppState),
    /// Saving the settings failed; the message is for the user.
    SaveFailed(String),
    /// The worker handled [`Command::Quit`]; no more events follow.
    Stopped,
}

enum Phase {
    Starting(SettingsStore),
    Running(Worker),
    Done,
}

struct Worker {
    store: SettingsStore,
    commands: mpsc::UnboundedReceiver<Command>,
    state: AppState,
}

impl Worker {
    /// Handles commands until one produces an event. `None` = channel closed.
    async fn next_event(&mut self) -> Option<Event> {
        loop {
            match self.commands.recv().await? {
                Command::Ping => {
                    self.state.pings += 1;
                    return Some(Event::State(self.state.clone()));
                }
                Command::SaveSettings(settings) => {
                    let store = self.store.clone();
                    let error =
                        match tokio::task::spawn_blocking(move || store.save(&settings)).await {
                            Ok(Ok(())) => continue,
                            Ok(Err(e)) => e.to_string(),
                            Err(e) => e.to_string(),
                        };
                    tracing::error!(%error, "saving settings failed");
                    return Some(Event::SaveFailed(error));
                }
                Command::Quit => return Some(Event::Stopped),
            }
        }
    }
}

/// Runs the core worker. Needs a tokio runtime.
pub fn run(store: SettingsStore) -> impl Stream<Item = Event> {
    futures::stream::unfold(Phase::Starting(store), |phase| async move {
        match phase {
            Phase::Starting(store) => {
                let (tx, commands) = mpsc::unbounded_channel();
                let worker = Worker {
                    store,
                    commands,
                    state: AppState::default(),
                };
                Some((Event::Ready(tx), Phase::Running(worker)))
            }
            Phase::Running(mut worker) => match worker.next_event().await? {
                Event::Stopped => Some((Event::Stopped, Phase::Done)),
                event => Some((event, Phase::Running(worker))),
            },
            Phase::Done => None,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::StreamExt;

    async fn start(
        dir: &tempfile::TempDir,
    ) -> (
        impl Stream<Item = Event> + Unpin,
        mpsc::UnboundedSender<Command>,
        SettingsStore,
    ) {
        let store = SettingsStore::new(dir.path().join("settings.toml"));
        let mut events = Box::pin(run(store.clone()));
        let Some(Event::Ready(tx)) = events.next().await else {
            panic!("first event must be Ready");
        };
        (events, tx, store)
    }

    #[tokio::test]
    async fn ping_returns_state() {
        let dir = tempfile::tempdir().unwrap();
        let (mut events, tx, _) = start(&dir).await;
        tx.send(Command::Ping).unwrap();
        tx.send(Command::Ping).unwrap();
        assert!(matches!(
            events.next().await,
            Some(Event::State(AppState { pings: 1 }))
        ));
        assert!(matches!(
            events.next().await,
            Some(Event::State(AppState { pings: 2 }))
        ));
    }

    #[tokio::test]
    async fn quit_stops_after_pending_saves() {
        let dir = tempfile::tempdir().unwrap();
        let (mut events, tx, store) = start(&dir).await;
        let settings = Settings {
            start_at_login: true,
            ..Settings::default()
        };
        tx.send(Command::SaveSettings(settings.clone())).unwrap();
        tx.send(Command::Quit).unwrap();
        assert!(matches!(events.next().await, Some(Event::Stopped)));
        assert!(events.next().await.is_none());
        assert_eq!(store.load(), settings);
    }

    #[tokio::test]
    async fn failed_save_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        // The settings path is a directory, so the rename fails.
        let store = SettingsStore::new(dir.path());
        let mut events = Box::pin(run(store));
        let Some(Event::Ready(tx)) = events.next().await else {
            panic!("first event must be Ready");
        };
        tx.send(Command::SaveSettings(Settings::default())).unwrap();
        assert!(matches!(events.next().await, Some(Event::SaveFailed(_))));
    }

    #[tokio::test]
    async fn dropped_sender_ends_stream() {
        let dir = tempfile::tempdir().unwrap();
        let (mut events, tx, _) = start(&dir).await;
        drop(tx);
        assert!(events.next().await.is_none());
    }
}
