use std::pin::Pin;

use futures::StreamExt;

use super::*;
use crate::clock::{Clock, TokioClock};
use crate::local_only::LocalItem;
use crate::model::SyncState;
use crate::secrets::{MemorySecrets, SecretError};
use crate::store::tests::at;
use crate::sync::connectivity::ErrorKind;
use crate::testing::FakeProvider;
use crate::timer::StartRequest;
use jiff::SignedDuration;

struct Harness {
    events: Pin<Box<dyn Stream<Item = Event> + Send>>,
    tx: mpsc::UnboundedSender<Command>,
    fake: FakeProvider,
    secrets: Arc<MemorySecrets>,
    clock: Arc<TokioClock>,
    settings: SettingsStore,
    dir: tempfile::TempDir,
    state: AppState,
}

fn config(
    dir: &tempfile::TempDir,
    fake: &FakeProvider,
    secrets: Arc<MemorySecrets>,
    clock: Arc<TokioClock>,
) -> CoreConfig {
    let fake = fake.clone();
    CoreConfig {
        settings: SettingsStore::new(dir.path().join("settings.toml")),
        db_path: Some(dir.path().join("stint.db")),
        registry: ProviderRegistry::new().with("fake", move |_| Arc::new(fake.clone())),
        secrets,
        clock,
        watch_network: false,
    }
}

impl Harness {
    async fn new() -> Self {
        Self::start(
            tempfile::tempdir().unwrap(),
            FakeProvider::new(),
            Arc::new(MemorySecrets::default()),
        )
        .await
    }

    async fn start(
        dir: tempfile::TempDir,
        fake: FakeProvider,
        secrets: Arc<MemorySecrets>,
    ) -> Self {
        let clock = Arc::new(TokioClock::starting_at(at(9, 0)));
        let config = config(&dir, &fake, secrets.clone(), clock.clone());
        let settings = config.settings.clone();
        let mut events: Pin<Box<dyn Stream<Item = Event> + Send>> = Box::pin(run(config));
        let Some(Event::Ready(tx)) = events.next().await else {
            panic!("first event must be Ready");
        };
        let mut h = Self {
            events,
            tx,
            fake,
            secrets,
            clock,
            settings,
            dir,
            state: AppState::default(),
        };
        h.wait(|s| !s.providers.is_empty()).await;
        h
    }

    fn send(&self, command: Command) {
        self.tx.send(command).unwrap();
    }

    /// Next event that is not a state snapshot (snapshots update `state`).
    async fn event(&mut self) -> Event {
        loop {
            match tokio::time::timeout(Duration::from_secs(600), self.events.next()).await {
                Ok(Some(Event::State(s))) => self.state = *s,
                Ok(Some(e)) => return e,
                Ok(None) => panic!("stream ended"),
                Err(e) => panic!("no event: {e}"),
            }
        }
    }

    /// Waits (in paused time) until a snapshot satisfies `f`.
    async fn wait(&mut self, f: impl Fn(&AppState) -> bool) -> &AppState {
        let deadline = Instant::now() + Duration::from_secs(3600);
        while !f(&self.state) {
            let left = deadline.saturating_duration_since(Instant::now());
            match tokio::time::timeout(left, self.events.next()).await {
                Ok(Some(Event::State(s))) => self.state = *s,
                Ok(Some(_)) => {}
                Ok(None) => panic!("stream ended"),
                Err(e) => panic!("condition not reached ({e}); last state: {:#?}", self.state),
            }
        }
        &self.state
    }

    async fn add_account(&mut self) -> AccountId {
        self.send(Command::AddAccount {
            kind: ProviderKind::new("fake"),
            credentials: Credentials::from([("api_key".to_owned(), "key-123456".to_owned())]),
            identity: Identity {
                person: "Ada".into(),
                organization: "Engines".into(),
                ..Identity::default()
            },
            default_sync_mode: SyncMode::Timer,
            replace: None,
        });
        let Event::AccountSaved(id) = self.event().await else {
            panic!("account not saved")
        };
        self.wait(|s| {
            s.current == Some(id)
                && !matches!(
                    s.connectivity,
                    Connectivity::Checking | Connectivity::LocalOnly
                )
        })
        .await;
        id
    }

    fn start_entry(&self, description: &str) -> TimeEntry {
        let mut entry = TimeEntry::started(self.clock.now());
        entry.description = description.into();
        self.send(Command::Change(Change::New {
            entry: entry.clone(),
            mode: None,
        }));
        entry
    }

    fn stop_entry(&self, entry: &TimeEntry) {
        self.send(Command::Change(Change::Stop {
            id: entry.id,
            end: self.clock.now(),
        }));
    }

    async fn idle(&mut self, secs: u64) {
        let end = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < end {
            if let Ok(Some(Event::State(s))) =
                tokio::time::timeout_at(end, self.events.next()).await
            {
                self.state = *s;
            }
        }
    }
}

fn store_of(h: &Harness) -> Store {
    Store::open(&h.dir.path().join("stint.db")).unwrap()
}

#[tokio::test(start_paused = true)]
async fn ping_returns_state() {
    let mut h = Harness::new().await;
    h.send(Command::Ping);
    h.send(Command::Ping);
    h.wait(|s| s.pings == 2).await;
}

#[tokio::test(start_paused = true)]
async fn quit_stops_after_pending_saves() {
    let mut h = Harness::new().await;
    let settings = Settings {
        start_at_login: true,
        ..Settings::default()
    };
    h.send(Command::SaveSettings(settings.clone()));
    h.send(Command::Quit);
    assert!(matches!(h.event().await, Event::Stopped));
    assert!(h.events.next().await.is_none());
    assert_eq!(h.settings.load(), settings);
}

#[tokio::test(start_paused = true)]
async fn failed_save_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeProvider::new();
    let mut cfg = config(
        &dir,
        &fake,
        Arc::default(),
        Arc::new(TokioClock::starting_at(at(9, 0))),
    );
    // The settings path is a directory, so the rename fails.
    cfg.settings = SettingsStore::new(dir.path());
    let mut events = Box::pin(run(cfg));
    let Some(Event::Ready(tx)) = events.next().await else {
        panic!()
    };
    tx.send(Command::SaveSettings(Settings::default())).unwrap();
    loop {
        match events.next().await {
            Some(Event::SaveFailed(_)) => break,
            Some(_) => {}
            None => panic!("no SaveFailed"),
        }
    }
}

#[tokio::test(start_paused = true)]
async fn dropped_sender_ends_stream() {
    let mut h = Harness::new().await;
    let (dummy, _) = mpsc::unbounded_channel();
    drop(std::mem::replace(&mut h.tx, dummy));
    while let Some(event) = h.events.next().await {
        assert!(matches!(event, Event::State(_)));
    }
}

#[tokio::test(start_paused = true)]
async fn local_only_by_default_without_network() {
    let mut h = Harness::new().await;
    assert_eq!(h.state.connectivity, Connectivity::LocalOnly);
    assert_eq!(h.state.provider_name, "Local only");
    assert_eq!(h.state.current, None);
    let entry = h.start_entry("offline work");
    h.wait(|s| s.running.as_ref().is_some_and(|r| r.id == entry.id))
        .await;
    h.stop_entry(&entry);
    h.wait(|s| s.running.is_none()).await;
    assert_eq!(
        h.fake.calls(),
        Vec::new(),
        "local-only never calls a provider"
    );
    assert_eq!(
        store_of(&h).entry(entry.id).unwrap().unwrap().targets,
        Vec::new()
    );
}

#[tokio::test(start_paused = true)]
async fn local_catalog_is_managed_by_the_user() {
    let mut h = Harness::new().await;
    h.send(Command::EditLocalCatalog(LocalEdit::AddClient {
        name: "Acme".into(),
    }));
    h.wait(|s| s.catalog.clients.len() == 1).await;
    h.send(Command::EditLocalCatalog(LocalEdit::AddProject {
        client_id: Some("acme".into()),
        name: "Website".into(),
    }));
    h.wait(|s| s.catalog.projects.len() == 1).await;
    assert_eq!(
        h.state.catalog.projects[0].client_id.as_deref(),
        Some("acme")
    );
    h.send(Command::EditLocalCatalog(LocalEdit::Rename {
        item: LocalItem::Client,
        id: "acme".into(),
        name: "Acme Corp".into(),
    }));
    h.wait(|s| {
        s.catalog
            .clients
            .first()
            .is_some_and(|c| c.name == "Acme Corp")
    })
    .await;
    // A duplicate name is refused with a notice.
    h.send(Command::EditLocalCatalog(LocalEdit::AddClient {
        name: "acme corp".into(),
    }));
    let Event::Notice(message) = h.event().await else {
        panic!("no notice")
    };
    assert_eq!(message, "Client \"acme corp\" already exists.");
    h.send(Command::EditLocalCatalog(LocalEdit::Delete {
        item: LocalItem::Client,
        id: "acme".into(),
    }));
    h.wait(|s| s.catalog.clients.is_empty() && s.catalog.projects.is_empty())
        .await;
}

#[tokio::test(start_paused = true)]
async fn entries_are_counted_by_client_and_project() {
    let mut h = Harness::new().await;
    h.send(Command::CountEntries {
        client: Some("Acme".into()),
        project: None,
    });
    let Event::EntryCount(count) = h.event().await else {
        panic!("no count")
    };
    assert_eq!(
        count,
        EntryCount {
            client: Some("Acme".into()),
            project: None,
            count: 0,
        }
    );
}

#[tokio::test(start_paused = true)]
async fn verify_then_add_account_makes_it_current() {
    let mut h = Harness::new().await;
    h.send(Command::VerifyCredentials {
        kind: ProviderKind::new("fake"),
        credentials: Credentials::from([("api_key".to_owned(), "k".to_owned())]),
    });
    let Event::Verified {
        result: Ok(identity),
        ..
    } = h.event().await
    else {
        panic!("not verified")
    };
    assert_eq!(identity.person, "Ada Lovelace");
    assert!(h.state.accounts.is_empty(), "verification saves nothing");

    let id = h.add_account().await;
    assert!(h.secrets.contains(id));
    let state = h.wait(|s| s.current == Some(id)).await;
    assert_eq!(state.accounts[0].account.identity.person, "Ada");
    assert_eq!(state.provider_name, "Fake");
    h.wait(|s| matches!(s.connectivity, Connectivity::Online))
        .await;
    assert!(
        h.fake.methods().contains(&"catalog"),
        "{:?}",
        h.fake.methods()
    );
}

#[tokio::test(start_paused = true)]
async fn invalid_credentials_save_nothing() {
    let mut h = Harness::new().await;
    h.fake.fail_next(
        "verify",
        ProviderError::Auth("invalid client secret".into()),
    );
    h.send(Command::VerifyCredentials {
        kind: ProviderKind::new("fake"),
        credentials: Credentials::new(),
    });
    let Event::Verified {
        result: Err(failure),
        ..
    } = h.event().await
    else {
        panic!()
    };
    assert_eq!(
        failure,
        VerifyFailure {
            message: "invalid client secret".into(),
            network: false
        }
    );

    h.fake
        .fail_next("verify", ProviderError::Network("dns".into()));
    h.send(Command::VerifyCredentials {
        kind: ProviderKind::new("fake"),
        credentials: Credentials::new(),
    });
    let Event::Verified {
        result: Err(failure),
        ..
    } = h.event().await
    else {
        panic!()
    };
    assert!(failure.network);
    assert_eq!(h.state.accounts, Vec::new());
}

#[tokio::test(start_paused = true)]
async fn unavailable_credential_store_saves_no_account() {
    let mut h = Harness::new().await;
    *h.secrets.fail.lock().unwrap() = Some(SecretError::Unavailable("no Secret Service".into()));
    h.send(Command::AddAccount {
        kind: ProviderKind::new("fake"),
        credentials: Credentials::new(),
        identity: Identity::default(),
        default_sync_mode: SyncMode::Timer,
        replace: None,
    });
    let Event::AccountFailed(message) = h.event().await else {
        panic!()
    };
    assert!(message.contains(crate::secrets::store_name()), "{message}");
    h.send(Command::Ping);
    h.wait(|s| s.pings == 1).await;
    assert_eq!(h.state.accounts, Vec::new());
}

#[tokio::test(start_paused = true)]
async fn secret_never_reaches_files_or_logs() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_owned();
    let mut h = Harness::start(dir, FakeProvider::new(), Arc::default()).await;
    h.add_account().await;
    h.send(Command::SaveSettings(Settings::default()));
    h.send(Command::Quit);
    while h.events.next().await.is_some() {}
    for entry in std::fs::read_dir(&path).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("key-123456"));
    }
    let debug = format!(
        "{:?}",
        Command::VerifyCredentials {
            kind: ProviderKind::new("fake"),
            credentials: Credentials::from([("api_key".to_owned(), "key-123456".to_owned())]),
        }
    );
    assert!(!debug.contains("key-123456"), "{debug}");
}

#[test]
fn provider_errors_are_logged_without_secrets() {
    use std::io::Write;
    #[derive(Clone, Default)]
    struct Buf(Arc<Mutex<Vec<u8>>>);
    impl Write for Buf {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let buf = Buf::default();
    let writer = buf.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || writer.clone())
        .with_ansi(false)
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap();
    rt.block_on(async {
        let mut h = Harness::new().await;
        // A provider that echoes the secret back in its error.
        h.fake.fail_next(
            "verify",
            ProviderError::from_status(400, "bad secret s3cr3t-value"),
        );
        h.send(Command::VerifyCredentials {
            kind: ProviderKind::new("fake"),
            credentials: Credentials::from([("api_key".to_owned(), "s3cr3t-value".to_owned())]),
        });
        let Event::Verified { result: Err(f), .. } = h.event().await else {
            panic!()
        };
        assert!(!f.message.contains("s3cr3t-value"));
    });
    let log = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
    assert!(log.contains("verification failed"), "{log}");
    assert!(log.contains("bad secret ***"), "{log}");
    assert!(!log.contains("s3cr3t-value"), "{log}");
}

#[tokio::test(start_paused = true)]
async fn start_stop_offline_then_recovery_pushes_within_30s() {
    let mut h = Harness::new().await;
    let id = h.add_account().await;
    h.fake.set_offline(true);
    let entry = h.start_entry("a");
    // Push fails, confirmation check fails: Offline with the time it dropped.
    let since = h.clock.now();
    h.wait(|s| matches!(s.connectivity, Connectivity::Offline { .. }))
        .await;
    h.stop_entry(&entry);
    let state = h
        .wait(|s| matches!(s.connectivity, Connectivity::Offline { pending: 2, .. }))
        .await;
    assert_eq!(
        state.connectivity,
        Connectivity::Offline { since, pending: 2 }
    );
    assert_eq!(
        store_of(&h)
            .entry(entry.id)
            .unwrap()
            .unwrap()
            .target(id)
            .unwrap()
            .state,
        SyncState::Pending
    );

    // Network returns: within 30 s it is pushed (in order) and Online.
    h.fake.set_offline(false);
    h.fake.clear_calls();
    let back = Instant::now();
    h.wait(|s| matches!(s.connectivity, Connectivity::Online))
        .await;
    assert!(Instant::now() - back <= Duration::from_secs(30));
    let methods: Vec<_> = h
        .fake
        .methods()
        .into_iter()
        .filter(|m| matches!(*m, "start" | "stop"))
        .collect();
    assert_eq!(methods, ["start", "stop"]);
    assert_eq!(
        store_of(&h)
            .entry(entry.id)
            .unwrap()
            .unwrap()
            .target(id)
            .unwrap()
            .state,
        SyncState::Synced
    );
}

#[tokio::test(start_paused = true)]
async fn single_transient_failure_stays_online() {
    let mut h = Harness::new().await;
    h.add_account().await;
    h.wait(|s| matches!(s.connectivity, Connectivity::Online))
        .await;
    h.fake
        .fail_next("start", ProviderError::Network("timeout".into()));
    h.start_entry("a");
    h.wait(|s| s.connectivity == Connectivity::Syncing { pending: 1 })
        .await;
    h.wait(|s| matches!(s.connectivity, Connectivity::Online))
        .await;
    assert!(h.fake.methods().contains(&"ping"));
    assert_ne!(h.state.accounts, Vec::new());
}

#[tokio::test(start_paused = true)]
async fn no_checks_while_online_and_idle() {
    let mut h = Harness::new().await;
    h.add_account().await;
    h.fake.clear_calls();
    h.idle(30 * 60).await;
    assert!(
        !h.fake.methods().contains(&"ping"),
        "{:?}",
        h.fake.methods()
    );
}

#[tokio::test(start_paused = true)]
async fn window_open_with_stale_status_checks() {
    let mut h = Harness::new().await;
    h.add_account().await;
    h.idle(20 * 60).await;
    h.fake.clear_calls();
    h.send(Command::WindowOpened);
    h.wait(|s| s.connectivity == Connectivity::Checking).await;
    h.wait(|s| matches!(s.connectivity, Connectivity::Online))
        .await;
    assert!(h.fake.methods().contains(&"ping"));
    // Opening again right away does not check.
    h.fake.clear_calls();
    h.send(Command::WindowClosed);
    h.send(Command::WindowOpened);
    h.idle(5).await;
    assert!(!h.fake.methods().contains(&"ping"));
}

#[tokio::test(start_paused = true)]
async fn leaving_sends_what_is_pending_then_pauses() {
    let mut h = Harness::new().await;
    h.add_account().await;
    h.send(Command::WindowOpened);
    h.start_entry("a");
    h.wait(|s| matches!(s.connectivity, Connectivity::Online) && s.running.is_some())
        .await;
    h.fake.clear_calls();
    // Stop and leave at once: the stop is sent before the answer.
    h.send(Command::Stop { end: None });
    h.send(Command::Suspended);
    assert!(matches!(h.event().await, Event::Flushed));
    assert!(h.fake.methods().contains(&"stop"));
    // Nothing is asked for while away.
    h.fake.clear_calls();
    h.idle(3600).await;
    assert_eq!(h.fake.methods(), Vec::<&str>::new());
    // The return checks the stale connection and pulls.
    h.send(Command::WindowOpened);
    h.idle(5).await;
    let methods = h.fake.methods();
    assert!(
        methods.contains(&"ping") && methods.contains(&"list"),
        "{methods:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn what_leaving_cannot_send_goes_out_on_return() {
    let mut h = Harness::new().await;
    h.add_account().await;
    h.send(Command::WindowOpened);
    h.fake.set_offline(true);
    h.start_entry("a");
    h.wait(|s| matches!(s.connectivity, Connectivity::Offline { .. }))
        .await;
    h.send(Command::Suspended);
    assert!(
        matches!(h.event().await, Event::Flushed),
        "gives up at once"
    );
    h.idle(60).await;
    h.fake.set_offline(false);
    h.fake.clear_calls();
    h.send(Command::WindowOpened);
    h.idle(1).await;
    assert!(
        h.fake.methods().contains(&"start"),
        "{:?}",
        h.fake.methods()
    );
}

#[tokio::test(start_paused = true)]
async fn retry_now_checks_at_once() {
    let mut h = Harness::new().await;
    h.add_account().await;
    h.fake.set_offline(true);
    h.start_entry("a");
    h.wait(|s| matches!(s.connectivity, Connectivity::Offline { .. }))
        .await;
    h.fake.set_offline(false);
    h.fake.clear_calls();
    h.send(Command::RetryNow);
    h.wait(|s| matches!(s.connectivity, Connectivity::Online))
        .await;
    assert_eq!(h.fake.methods().first(), Some(&"ping"));
}

#[tokio::test(start_paused = true)]
async fn revoked_credentials_need_attention_and_pause_sync() {
    let mut h = Harness::new().await;
    h.add_account().await;
    h.fake
        .fail_next("start", ProviderError::Auth("token revoked".into()));
    h.start_entry("a");
    let state = h
        .wait(|s| matches!(s.connectivity, Connectivity::ProviderError { .. }))
        .await;
    assert_eq!(
        state.connectivity,
        Connectivity::ProviderError {
            kind: ErrorKind::Auth,
            provider: "Fake".into(),
            message: "token revoked".into()
        }
    );
    assert_eq!(
        state.accounts[0].account.needs_attention.as_deref(),
        Some("token revoked")
    );
    h.fake.clear_calls();
    h.idle(3600).await;
    assert!(!h.fake.methods().contains(&"start"), "syncing paused");
    // A later check succeeds (window opened): still paused, still shown.
    h.send(Command::WindowOpened);
    h.idle(10).await;
    assert!(h.fake.methods().contains(&"ping"), "{:?}", h.fake.methods());
    assert!(
        matches!(
            h.state.connectivity,
            Connectivity::ProviderError {
                kind: ErrorKind::Auth,
                ..
            }
        ),
        "{:?}",
        h.state.connectivity
    );
}

#[tokio::test(start_paused = true)]
async fn service_error_is_not_offline() {
    let mut h = Harness::new().await;
    h.add_account().await;
    h.fake
        .fail_next("start", ProviderError::from_status(503, "maintenance"));
    h.start_entry("a");
    let state = h
        .wait(|s| matches!(s.connectivity, Connectivity::ProviderError { .. }))
        .await;
    assert!(matches!(
        &state.connectivity,
        Connectivity::ProviderError {
            kind: ErrorKind::Service,
            ..
        }
    ));
}

#[tokio::test(start_paused = true)]
async fn catalog_refreshes_hourly_and_survives_offline() {
    let mut h = Harness::new().await;
    h.fake.set_catalog(Catalog {
        projects: vec![crate::model::Project {
            id: "p1".into(),
            name: "Web".into(),
            client_id: None,
            archived: false,
            color: None,
        }],
        ..Catalog::default()
    });
    h.add_account().await;
    h.wait(|s| s.catalog.projects.len() == 1).await;
    h.fake.set_catalog(Catalog {
        projects: vec![
            crate::model::Project {
                id: "p1".into(),
                name: "Web".into(),
                client_id: None,
                archived: false,
                color: None,
            },
            crate::model::Project {
                id: "p2".into(),
                name: "New".into(),
                client_id: None,
                archived: false,
                color: None,
            },
            crate::model::Project {
                id: "p3".into(),
                name: "Old".into(),
                client_id: None,
                archived: true,
                color: None,
            },
        ],
        ..Catalog::default()
    });
    h.fake.clear_calls();
    h.idle(3610).await;
    assert_eq!(
        h.fake.methods().iter().filter(|m| **m == "catalog").count(),
        1,
        "hourly"
    );
    assert_eq!(
        h.state.catalog.projects.len(),
        2,
        "archived project not offered"
    );
    h.fake.set_offline(true);
    h.send(Command::RefreshCatalog);
    h.idle(60).await;
    assert_eq!(h.state.catalog.projects.len(), 2, "cached catalog kept");
}

#[tokio::test(start_paused = true)]
async fn catch_up_is_offered_on_login_and_sends_entries() {
    let mut h = Harness::new().await;
    for i in 0..3 {
        let mut e = TimeEntry::started(h.clock.now() - SignedDuration::from_hours(5 - i));
        e.end = Some(e.start + SignedDuration::from_mins(30));
        h.send(Command::Change(Change::New {
            entry: e,
            mode: None,
        }));
    }
    let id = h.add_account().await;
    let state = h.wait(|s| s.catch_up.is_some()).await;
    let offer = state.catch_up.clone().unwrap();
    assert_eq!((offer.provider.as_str(), offer.plan.total()), ("Fake", 3));
    h.send(Command::CatchUp {
        include_unmatched: true,
    });
    h.wait(|s| s.catch_up.is_none()).await;
    h.idle(10).await;
    assert_eq!(h.state.catch_up_waiting, 0, "caught up");
    assert_eq!(
        h.fake.methods().iter().filter(|m| **m == "create").count(),
        3
    );
    assert_eq!(store_of(&h).pending_count(id).unwrap(), 0);
}

#[tokio::test(start_paused = true)]
async fn not_now_keeps_the_waiting_count_and_the_offer_returns() {
    let mut h = Harness::new().await;
    let mut e = TimeEntry::started(h.clock.now() - SignedDuration::from_hours(2));
    e.end = Some(e.start + SignedDuration::from_mins(30));
    h.send(Command::Change(Change::New {
        entry: e,
        mode: None,
    }));
    h.add_account().await;
    h.wait(|s| s.catch_up.is_some()).await;
    h.send(Command::DismissCatchUp);
    h.wait(|s| s.catch_up.is_none()).await;
    h.idle(10).await;
    assert!(!h.fake.methods().contains(&"create"));
    assert_eq!(h.state.catch_up_waiting, 1, "kept after Not now");
    h.send(Command::OfferCatchUp);
    h.wait(|s| s.catch_up.as_ref().is_some_and(|c| c.plan.total() == 1))
        .await;
    h.send(Command::DismissCatchUp);
    h.send(Command::SetCurrentAccount(None));
    let state = h.wait(|s| s.current.is_none()).await;
    assert_eq!(state.catch_up_waiting, 0, "another account: no count");
}

#[tokio::test(start_paused = true)]
async fn no_question_when_nothing_to_sync() {
    let mut h = Harness::new().await;
    h.add_account().await;
    h.idle(10).await;
    assert!(h.state.catch_up.is_none());
    assert_eq!(h.state.catch_up_waiting, 0);
}

#[tokio::test(start_paused = true)]
async fn switching_while_running_is_refused() {
    let mut h = Harness::new().await;
    let id = h.add_account().await;
    h.send(Command::SetCurrentAccount(None));
    h.wait(|s| s.current.is_none()).await;
    h.start_entry("running");
    h.wait(|s| s.running.is_some()).await;
    h.send(Command::SetCurrentAccount(Some(id)));
    let Event::Notice(message) = h.event().await else {
        panic!()
    };
    assert!(message.contains("Stop the running entry"));
    assert_eq!(h.state.current, None);
}

#[tokio::test(start_paused = true)]
async fn remove_account_reports_pending_and_keeps_entries() {
    let mut h = Harness::new().await;
    let id = h.add_account().await;
    h.fake.set_offline(true);
    let e = h.start_entry("a");
    h.stop_entry(&e);
    h.wait(|s| s.accounts.first().is_some_and(|a| a.pending == 2))
        .await;
    h.send(Command::RemoveAccount(id));
    h.wait(|s| s.accounts.is_empty() && s.connectivity == Connectivity::LocalOnly)
        .await;
    h.idle(1).await;
    assert!(!h.secrets.contains(id));
    let kept = store_of(&h).entry(e.id).unwrap().unwrap();
    assert_eq!(kept.targets, Vec::new());
    assert_eq!(kept.description, "a");
}

#[tokio::test(start_paused = true)]
async fn pull_imports_remote_entries() {
    let mut h = Harness::new().await;
    h.add_account().await;
    h.fake.put_remote(remote_entry(
        "from web",
        h.clock.now() - SignedDuration::from_hours(2),
        h.clock.now() - SignedDuration::from_hours(1),
    ));
    h.send(Command::Refresh);
    h.idle(5).await;
    let store = store_of(&h);
    let e = store.all_entries().unwrap();
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].description, "from web");
}

/// Started here, stopped on another device, then this app is opened again.
#[tokio::test(start_paused = true)]
async fn entry_stopped_elsewhere_stops_when_the_window_opens() {
    let mut h = Harness::new().await;
    h.add_account().await;
    h.start_entry("shared");
    h.wait(|s| s.running.is_some()).await;
    h.idle(5).await;
    let mut remote = h.fake.remote().into_values().next().unwrap();
    let end = h.clock.now();
    remote.end = Some(end);
    h.fake.put_remote(remote);
    h.fake.clear_calls();
    h.send(Command::WindowOpened);
    h.wait(|s| s.running.is_none()).await;
    h.idle(60).await;
    assert_eq!(store_of(&h).all_entries().unwrap()[0].end, Some(end));
    let ends: Vec<_> = h.fake.remote().into_values().map(|r| r.end).collect();
    assert_eq!(ends, [Some(end)], "not started again");
}

/// A provider whose list misses a new entry for a moment.
#[tokio::test(start_paused = true)]
async fn started_entry_missing_from_the_next_list_keeps_running() {
    let mut h = Harness::new().await;
    h.add_account().await;
    h.send(Command::WindowOpened);
    h.start_entry("new");
    h.wait(|s| s.running.is_some()).await;
    h.idle(1).await;
    assert_eq!(h.fake.remote().len(), 1);
    let late = std::mem::take(&mut h.fake.state.lock().unwrap().remote);
    h.send(Command::Refresh);
    h.idle(5).await;
    assert!(h.state.running.is_some());
    h.fake.state.lock().unwrap().remote = late;
    h.idle(60).await;
    assert!(h.state.running.is_some());
}

#[tokio::test(start_paused = true)]
async fn refresh_shows_in_the_status() {
    let mut h = Harness::new().await;
    h.add_account().await;
    h.idle(5).await;
    h.send(Command::Refresh);
    h.wait(|s| s.connectivity == Connectivity::Checking).await;
    h.wait(|s| s.connectivity == Connectivity::Online).await;
}

#[tokio::test(start_paused = true)]
async fn crash_with_pending_changes_resumes_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeProvider::new();
    let secrets = Arc::new(MemorySecrets::default());
    let entry = {
        let mut h = Harness::start(dir, fake.clone(), secrets.clone()).await;
        h.add_account().await;
        fake.set_offline(true);
        let e = h.start_entry("survives");
        h.wait(|s| matches!(s.connectivity, Connectivity::Offline { .. }))
            .await;
        // Dropping the stream without Quit simulates a crash.
        (e, h.dir)
    };
    fake.set_offline(false);
    fake.clear_calls();
    let mut h = Harness::start(entry.1, fake.clone(), secrets).await;
    h.wait(|s| matches!(s.connectivity, Connectivity::Online))
        .await;
    h.idle(10).await;
    assert!(fake.methods().contains(&"start"));
    let _ = entry.0;
}

/// For example after a restore on another phone.
#[tokio::test(start_paused = true)]
async fn account_without_its_secret_needs_attention() {
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeProvider::new();
    let (id, dir) = {
        let mut h = Harness::start(dir, fake.clone(), Arc::default()).await;
        let id = h.add_account().await;
        h.start_entry("kept");
        h.idle(10).await;
        (id, h.dir)
    };
    fake.clear_calls();
    let mut h = Harness::start(dir, fake.clone(), Arc::default()).await;
    let state = h
        .wait(|s| matches!(s.connectivity, Connectivity::ProviderError { .. }))
        .await;
    assert_eq!(state.accounts[0].account.id, id);
    let reason = state.accounts[0].account.needs_attention.as_deref();
    assert!(
        reason.is_some_and(|r| r.contains("credentials are missing")),
        "{reason:?}"
    );
    assert_eq!(state.running.as_ref().unwrap().description, "kept");
    assert_eq!(fake.methods(), Vec::<&str>::new());
}

#[tokio::test(start_paused = true)]
async fn newer_store_is_reported_and_not_modified() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("stint.db");
    {
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.execute_batch("CREATE TABLE schema_version (version INTEGER NOT NULL); INSERT INTO schema_version VALUES (999);").unwrap();
    }
    let before = std::fs::read(&db).unwrap();
    let h = Harness::start(dir, FakeProvider::new(), Arc::default()).await;
    assert!(
        h.state
            .store_error
            .as_deref()
            .is_some_and(|e| e.contains("newer version"))
    );
    assert_eq!(std::fs::read(&db).unwrap(), before);
}

#[test]
fn job_coalesces_requests_while_running() {
    let mut job = Job::default();
    assert!(job.request(), "starts when idle");
    assert!(!job.request(), "not twice");
    assert!(job.finish(), "requested meanwhile: run again");
    assert!(job.request());
    assert!(!job.finish());
}

/// A pull whose list was taken before a push landed must not undo the push.
#[tokio::test(start_paused = true)]
async fn stale_pull_does_not_undo_a_push() {
    let mut h = Harness::new().await;
    h.add_account().await;
    h.idle(1).await;
    // A pull takes its (empty) snapshot and stalls...
    let gate = Arc::new(tokio::sync::Notify::new());
    h.fake.state.lock().unwrap().hold_list = Some(gate.clone());
    h.send(Command::Refresh);
    h.idle(1).await;
    // ...while a new entry is created at the provider, then deleted locally.
    let mut created = TimeEntry::started(h.clock.now() - SignedDuration::from_hours(2));
    created.end = Some(created.start + SignedDuration::from_mins(30));
    created.description = "created".into();
    let mut deleted = TimeEntry::started(h.clock.now() - SignedDuration::from_hours(4));
    deleted.end = Some(deleted.start + SignedDuration::from_mins(30));
    deleted.description = "deleted".into();
    for entry in [&created, &deleted] {
        h.send(Command::Change(Change::New {
            entry: entry.clone(),
            mode: None,
        }));
    }
    h.idle(1).await;
    assert_eq!(h.fake.remote().len(), 2);
    h.send(Command::Change(Change::Delete(deleted.id)));
    h.idle(1).await;
    assert_eq!(h.fake.remote().len(), 1);
    // The stale snapshot (from before both) arrives.
    h.fake.state.lock().unwrap().hold_list = None;
    gate.notify_one();
    h.idle(60).await;
    let create_calls = h
        .fake
        .methods()
        .into_iter()
        .filter(|m| *m == "create")
        .count();
    assert_eq!(create_calls, 2, "{:?}", h.fake.methods());
    assert_eq!(h.fake.remote().len(), 1);
    let store = store_of(&h);
    assert!(store.entry(deleted.id).unwrap().is_none());
    let live: Vec<_> = store
        .all_entries()
        .unwrap()
        .into_iter()
        .filter(|e| !e.deleted)
        .map(|e| e.description)
        .collect();
    assert_eq!(live, ["created"]);
}

#[tokio::test(start_paused = true)]
async fn switching_accounts_mid_sync_keeps_syncing() {
    let mut h = Harness::new().await;
    h.add_account().await;
    // A push for the first account is in flight (create waits on the gate)...
    let gate = Arc::new(tokio::sync::Notify::new());
    h.fake.state.lock().unwrap().hold_create = Some(gate.clone());
    let mut first = TimeEntry::started(h.clock.now() - SignedDuration::from_hours(2));
    first.end = Some(first.start + SignedDuration::from_mins(30));
    h.send(Command::Change(Change::New {
        entry: first,
        mode: None,
    }));
    h.idle(1).await;
    // ...when another account becomes current; then the push finishes.
    let second = h.add_account().await;
    h.fake.state.lock().unwrap().hold_create = None;
    gate.notify_one();
    h.idle(1).await;
    // The second account still pushes its own changes.
    h.fake.clear_calls();
    let mut next = TimeEntry::started(h.clock.now() - SignedDuration::from_hours(1));
    next.end = Some(next.start + SignedDuration::from_mins(10));
    h.send(Command::Change(Change::New {
        entry: next,
        mode: None,
    }));
    h.idle(10).await;
    assert!(
        h.fake.methods().contains(&"create"),
        "{:?}",
        h.fake.methods()
    );
    assert_eq!(h.state.current, Some(second));
}

#[tokio::test(start_paused = true)]
async fn adding_an_account_while_running_keeps_the_current_one() {
    let mut h = Harness::new().await;
    let first = h.add_account().await;
    h.start_entry("running");
    h.wait(|s| s.running.is_some()).await;
    h.send(Command::AddAccount {
        kind: ProviderKind::new("fake"),
        credentials: Credentials::new(),
        identity: Identity::default(),
        default_sync_mode: SyncMode::Timer,
        replace: None,
    });
    let Event::AccountSaved(second) = h.event().await else {
        panic!("not saved")
    };
    let Event::Notice(message) = h.event().await else {
        panic!("no notice")
    };
    assert!(message.contains("Stop the running entry"), "{message}");
    h.wait(|s| s.accounts.len() == 2).await;
    assert_eq!(h.state.current, Some(first));
    assert_ne!(first, second);
}

#[tokio::test(start_paused = true)]
async fn reconnecting_updates_identity() {
    let mut h = Harness::new().await;
    let id = h.add_account().await;
    h.send(Command::AddAccount {
        kind: ProviderKind::new("fake"),
        credentials: Credentials::new(),
        identity: Identity {
            person: "Grace".into(),
            organization: "Navy".into(),
            ..Identity::default()
        },
        default_sync_mode: SyncMode::Timer,
        replace: Some(id),
    });
    h.wait(|s| {
        s.accounts
            .first()
            .is_some_and(|a| a.account.identity.person == "Grace")
    })
    .await;
    assert_eq!(h.state.accounts.len(), 1);
}

#[tokio::test(start_paused = true)]
async fn pulls_regularly_while_an_entry_runs_with_window_closed() {
    let mut h = Harness::new().await;
    h.add_account().await;
    h.start_entry("running");
    h.wait(|s| s.running.is_some()).await;
    h.idle(10).await;
    h.fake.clear_calls();
    h.idle(11 * 60).await;
    let pulls = h.fake.methods().iter().filter(|m| **m == "list").count();
    assert!(pulls >= 2, "{:?}", h.fake.methods());
}

// ---- start / stop (change 6) ----

fn start_cmd(h: &Harness, request: StartRequest) {
    h.send(Command::Start {
        request,
        mode: None,
    });
}

#[tokio::test(start_paused = true)]
async fn start_with_defaults_runs_now_and_stop_ends_now() {
    let mut h = Harness::new().await;
    let now = h.clock.now();
    start_cmd(&h, StartRequest::default());
    let state = h.wait(|s| s.running.is_some()).await;
    let running = state.running.clone().unwrap();
    assert_eq!(running.start, now);
    assert_eq!(
        (
            running.client.as_ref(),
            running.project.as_ref(),
            running.description.as_str()
        ),
        (None, None, "")
    );
    h.idle(90).await;
    h.send(Command::Stop { end: None });
    let state = h.wait(|s| s.running.is_none()).await;
    assert_eq!(state.last_end, Some(now + SignedDuration::from_secs(90)));
}

#[tokio::test(start_paused = true)]
async fn switch_stops_running_at_new_start() {
    let mut h = Harness::new().await;
    start_cmd(
        &h,
        StartRequest {
            project: Some("A".into()),
            ..StartRequest::default()
        },
    );
    h.wait(|s| s.running.is_some()).await;
    h.idle(600).await;
    let switch_at = h.clock.now();
    start_cmd(
        &h,
        StartRequest {
            project: Some("B".into()),
            ..StartRequest::default()
        },
    );
    let state = h
        .wait(|s| {
            s.running
                .as_ref()
                .is_some_and(|r| r.project.as_deref() == Some("B"))
        })
        .await;
    assert_eq!(state.last_end, Some(switch_at));
    assert_eq!(state.recent.projects, ["B", "A"]);
}

#[tokio::test(start_paused = true)]
async fn invalid_starts_and_stops_are_refused_with_a_reason() {
    let mut h = Harness::new().await;
    let now = h.clock.now();
    start_cmd(
        &h,
        StartRequest {
            start: Some(now + SignedDuration::from_mins(5)),
            ..StartRequest::default()
        },
    );
    let Event::Notice(message) = h.event().await else {
        panic!()
    };
    assert!(message.contains("future"), "{message}");
    start_cmd(
        &h,
        StartRequest {
            start: Some(now - SignedDuration::from_mins(30)),
            ..StartRequest::default()
        },
    );
    h.wait(|s| s.running.is_some()).await;
    h.send(Command::Stop {
        end: Some(now - SignedDuration::from_hours(1)),
    });
    let Event::Notice(message) = h.event().await else {
        panic!()
    };
    assert!(message.contains("after the start"), "{message}");
    // Stopping earlier than now is fine.
    h.send(Command::Stop {
        end: Some(now - SignedDuration::from_mins(10)),
    });
    let state = h.wait(|s| s.running.is_none()).await;
    assert_eq!(state.last_end, Some(now - SignedDuration::from_mins(10)));
    // A start before the previous end overlaps.
    start_cmd(
        &h,
        StartRequest {
            start: Some(now - SignedDuration::from_mins(20)),
            ..StartRequest::default()
        },
    );
    let Event::Notice(message) = h.event().await else {
        panic!()
    };
    assert!(message.contains("overlaps"), "{message}");
}

#[tokio::test(start_paused = true)]
async fn start_again_refuses_a_deleted_entry() {
    let mut h = Harness::new().await;
    start_cmd(&h, StartRequest::default());
    let first = h
        .wait(|s| s.running.is_some())
        .await
        .running
        .clone()
        .unwrap();
    h.send(Command::Stop { end: None });
    h.wait(|s| s.running.is_none()).await;
    h.send(Command::Change(Change::Delete(first.id)));
    h.idle(60).await;
    h.send(Command::StartAgain(first.id));
    h.idle(60).await;
    assert_eq!(h.state.running, None);
}

#[tokio::test(start_paused = true)]
async fn start_again_copies_fields_and_starts_now() {
    let mut h = Harness::new().await;
    start_cmd(
        &h,
        StartRequest {
            client: Some("Acme".into()),
            project: Some("Web".into()),
            activity: Some("Dev".into()),
            description: "x".into(),
            start: None,
        },
    );
    let first = h
        .wait(|s| s.running.is_some())
        .await
        .running
        .clone()
        .unwrap();
    h.send(Command::Stop { end: None });
    h.wait(|s| s.running.is_none()).await;
    h.idle(60).await;
    h.send(Command::StartAgain(first.id));
    let again = h
        .wait(|s| s.running.is_some())
        .await
        .running
        .clone()
        .unwrap();
    assert_ne!(again.id, first.id);
    assert_eq!(
        (
            again.client,
            again.project,
            again.activity,
            again.description
        ),
        (
            first.client,
            first.project,
            first.activity,
            first.description
        )
    );
    assert_eq!(again.start, h.clock.now());
}

#[tokio::test(start_paused = true)]
async fn provider_capabilities_are_enforced_in_core() {
    let fake = FakeProvider::new();
    fake.state.lock().unwrap().capabilities = Capabilities {
        activities: false,
        backdated_start: false,
        ..Capabilities::default()
    };
    let mut h = Harness::start(tempfile::tempdir().unwrap(), fake, Arc::default()).await;
    h.add_account().await;
    start_cmd(
        &h,
        StartRequest {
            activity: Some("Dev".into()),
            ..StartRequest::default()
        },
    );
    let Event::Notice(message) = h.event().await else {
        panic!()
    };
    assert!(message.contains("no activities"), "{message}");
    start_cmd(
        &h,
        StartRequest {
            start: Some(h.clock.now() - SignedDuration::from_hours(1)),
            ..StartRequest::default()
        },
    );
    let Event::Notice(message) = h.event().await else {
        panic!()
    };
    assert!(message.contains("only starts entries now"), "{message}");
    assert!(h.state.running.is_none());
}

#[tokio::test(start_paused = true)]
async fn start_and_stop_reach_the_provider_in_order() {
    let mut h = Harness::new().await;
    h.add_account().await;
    h.fake.clear_calls();
    start_cmd(&h, StartRequest::default());
    h.wait(|s| s.running.is_some()).await;
    h.send(Command::Stop { end: None });
    h.wait(|s| s.running.is_none()).await;
    h.idle(10).await;
    let m: Vec<_> = h
        .fake
        .methods()
        .into_iter()
        .filter(|m| matches!(*m, "start" | "stop"))
        .collect();
    assert_eq!(m, ["start", "stop"]);
}

// ---- history (change 7) ----

fn remote_entry(key: &str, start: Timestamp, end: Timestamp) -> RemoteEntry {
    RemoteEntry {
        remote: crate::model::RemoteRef::new(key),
        sync_mode: SyncMode::Timer,
        kind: crate::model::EntryKind::Work,
        start,
        end: Some(end),
        client_id: None,
        project_id: None,
        activity_id: None,
        description: key.into(),
        deleted: false,
        modified_by: None,
        locked: false,
    }
}

#[tokio::test(start_paused = true)]
async fn history_pages_pull_only_the_new_range() {
    let mut h = Harness::new().await;
    let tz = jiff::tz::TimeZone::system();
    let now = h.clock.now();
    let (one, two) = (
        crate::history::page_range(1, now, &tz),
        crate::history::page_range(2, now, &tz),
    );
    h.add_account().await;
    h.wait(|s| s.history_complete).await;
    // 20 days ago: on the second page.
    let day = SignedDuration::from_hours(24);
    h.fake.put_remote(remote_entry(
        "old",
        now - day * 20,
        now - day * 20 + SignedDuration::from_hours(1),
    ));
    let gate = Arc::new(tokio::sync::Notify::new());
    {
        let mut s = h.fake.state.lock().unwrap();
        s.listed.clear();
        s.hold_list = Some(gate.clone());
    }
    h.send(Command::SetHistoryPages(2));
    h.wait(|s| s.history_loading && !s.history_complete).await;
    h.fake.state.lock().unwrap().hold_list = None;
    gate.notify_one();
    let s = h
        .wait(|s| s.history.iter().any(|e| e.description == "old"))
        .await;
    assert!(s.history_complete && !s.history_loading);
    assert_eq!(
        h.fake.state.lock().unwrap().listed,
        [DateRange::new(two.start, one.start)]
    );

    // Shrinking pulls nothing; Refresh pulls all that is loaded.
    h.send(Command::SetHistoryPages(1));
    h.idle(5).await;
    assert_eq!(h.fake.state.lock().unwrap().listed.len(), 1);
    assert!(
        h.state.history.is_empty(),
        "the old entry is outside the range"
    );
    h.send(Command::SetHistoryPages(2));
    h.send(Command::Refresh);
    h.idle(5).await;
    let listed = h.fake.state.lock().unwrap().listed.clone();
    assert_eq!(listed.last().map(|r| r.start), Some(two.start));
}

/// A harness on the last evening of a 30-day month, so the month starts
/// before the first history page.
async fn at_month_end() -> (Harness, Timestamp, Timestamp) {
    let mut h = Harness::new().await;
    let tz = jiff::tz::TimeZone::system();
    let evening = jiff::civil::date(2026, 11, 30)
        .at(18, 0, 0, 0)
        .to_zoned_datetime(tz.clone())
        .unwrap()
        .timestamp();
    let wait = evening.duration_since(h.clock.now());
    h.idle(u64::try_from(wait.as_secs()).unwrap()).await;
    let now = h.clock.now();
    let start = month::start(now, &tz);
    assert!(start < crate::history::page_range(1, now, &tz).start);
    (h, now, start)
}

#[tokio::test(start_paused = true)]
async fn month_window_loads_the_whole_month() {
    let (mut h, now, start) = at_month_end().await;
    let hour = SignedDuration::from_hours(1);
    // Before the month, across its start, and early in it.
    for (id, from, to) in [
        ("october", start - hour * 3, start - hour * 2),
        ("across", start - hour, start + hour),
        ("early", start + hour * 9, start + hour * 10),
    ] {
        h.fake.put_remote(remote_entry(id, from, to));
    }
    h.add_account().await;
    h.wait(|s| s.history_complete).await;
    assert_eq!(h.state.month, None, "nothing more is loaded without it");
    assert!(h.state.history.is_empty(), "not on the first page");

    let gate = Arc::new(tokio::sync::Notify::new());
    {
        let mut s = h.fake.state.lock().unwrap();
        s.listed.clear();
        s.hold_list = Some(gate.clone());
    }
    h.send(Command::MonthOpened);
    let s = h.wait(|s| s.month.is_some()).await;
    let month = s.month.as_ref().unwrap();
    assert!(
        month.loading && !month.complete,
        "older entries are missing until the pull ends"
    );
    assert!(s.history_complete, "the history itself is complete");
    h.fake.state.lock().unwrap().hold_list = None;
    gate.notify_one();
    let s = h
        .wait(|s| s.month.as_ref().is_some_and(|m| m.complete))
        .await;
    let month = s.month.clone().unwrap();
    assert!(!month.loading);
    let names: Vec<_> = month
        .entries
        .iter()
        .map(|e| e.description.as_str())
        .collect();
    assert_eq!(names, ["early", "across"]);
    assert!(s.history.is_empty(), "the history keeps its page");
    assert_eq!(h.fake.state.lock().unwrap().listed[0].start, start);
    let sum = month::Summary::new(&month.entries, None, now, &jiff::tz::TimeZone::system());
    assert_eq!((sum.work, sum.days), (hour * 2, 1));

    // Pulled regularly while open (without the main window), not after.
    let pulls = |h: &Harness| h.fake.state.lock().unwrap().listed.len();
    h.idle(PULL_EVERY.as_secs() + 5).await;
    assert_eq!(pulls(&h), 2);
    assert_eq!(
        h.fake.state.lock().unwrap().listed[1].start,
        crate::history::page_range(1, now, &jiff::tz::TimeZone::system()).start,
        "the whole month only once"
    );
    assert!(h.state.month.as_ref().unwrap().complete);
    h.send(Command::Refresh);
    h.idle(5).await;
    assert_eq!(
        h.fake.state.lock().unwrap().listed[2].start,
        start,
        "Refresh pulls all of it again"
    );
    h.send(Command::MonthClosed);
    h.wait(|s| s.month.is_none()).await;
    h.idle(PULL_EVERY.as_secs() * 2).await;
    assert_eq!(pulls(&h), 3);
}

#[tokio::test(start_paused = true)]
async fn closing_the_month_window_keeps_pulling_a_running_entry() {
    let mut h = Harness::new().await;
    h.add_account().await;
    h.start_entry("a");
    h.send(Command::MonthOpened);
    h.wait(|s| s.running.is_some() && s.month.as_ref().is_some_and(|m| m.complete))
        .await;
    h.send(Command::MonthClosed);
    h.wait(|s| s.month.is_none()).await;
    h.fake.state.lock().unwrap().listed.clear();
    h.idle(PULL_EVERY.as_secs() + 5).await;
    assert!(
        !h.fake.state.lock().unwrap().listed.is_empty(),
        "a stop at the provider is still noticed"
    );
}

#[tokio::test(start_paused = true)]
async fn month_stays_incomplete_when_its_pull_fails() {
    let (mut h, _, _) = at_month_end().await;
    h.add_account().await;
    h.wait(|s| s.history_complete).await;
    h.fake.set_offline(true);
    h.send(Command::MonthOpened);
    h.wait(|s| s.month.as_ref().is_some_and(|m| !m.loading))
        .await;
    assert!(!h.state.month.as_ref().unwrap().complete);
}

#[tokio::test(start_paused = true)]
async fn month_pulled_before_is_incomplete_until_pulled_again() {
    let (mut h, _, start) = at_month_end().await;
    h.add_account().await;
    h.send(Command::MonthOpened);
    h.wait(|s| s.month.as_ref().is_some_and(|m| m.complete))
        .await;
    h.send(Command::MonthClosed);
    h.wait(|s| s.month.is_none()).await;

    // Meanwhile entries may have been added elsewhere.
    h.fake.set_offline(true);
    h.send(Command::MonthOpened);
    let s = h.wait(|s| s.month.is_some()).await;
    assert!(!s.month.as_ref().unwrap().complete, "not asked yet");
    h.wait(|s| s.month.as_ref().is_some_and(|m| !m.loading))
        .await;
    assert!(!h.state.month.as_ref().unwrap().complete, "the pull failed");

    // The next regular pull gets the whole month.
    h.fake.set_offline(false);
    h.fake.state.lock().unwrap().listed.clear();
    h.wait(|s| s.month.as_ref().is_some_and(|m| m.complete))
        .await;
    assert_eq!(h.fake.state.lock().unwrap().listed[0].start, start);

    // A later failed pull may have missed new entries too.
    h.fake.set_offline(true);
    h.wait(|s| s.month.as_ref().is_some_and(|m| !m.complete))
        .await;
}

#[tokio::test(start_paused = true)]
async fn local_only_month_is_complete() {
    let mut h = Harness::new().await;
    h.send(Command::MonthOpened);
    let s = h.wait(|s| s.month.is_some()).await;
    let month = s.month.as_ref().unwrap();
    assert!(month.complete && !month.loading);
}

#[tokio::test(start_paused = true)]
async fn local_only_history_is_complete() {
    let mut h = Harness::new().await;
    let e = h.start_entry("a");
    h.idle(60).await;
    h.stop_entry(&e);
    let s = h.wait(|s| s.history.len() == 1).await;
    assert!(s.history_complete && !s.history_loading);
}

// ---- editing (change 8) ----

/// A finished entry from 1 h to 30 min ago, created through the worker.
async fn finished_entry(h: &mut Harness, description: &str) -> TimeEntry {
    let e = h.start_entry(description);
    h.idle(60).await;
    h.stop_entry(&e);
    h.idle(5).await;
    store_of(h).entry(e.id).unwrap().unwrap()
}

#[tokio::test(start_paused = true)]
async fn edit_is_validated_and_saved() {
    let mut h = Harness::new().await;
    h.add_account().await;
    let e = finished_entry(&mut h, "a").await;
    let mut bad = e.clone();
    bad.end = Some(bad.start - SignedDuration::from_mins(1));
    h.send(Command::Change(Change::Edit {
        entry: bad,
        mode: None,
        linked: vec![],
    }));
    let Event::Notice(message) = h.event().await else {
        panic!()
    };
    assert_eq!(message, "The end must be after the start.");
    let mut good = e.clone();
    good.start = e.start - SignedDuration::from_mins(30);
    good.description = "b".into();
    h.send(Command::Change(Change::Edit {
        entry: good,
        mode: None,
        linked: vec![],
    }));
    h.idle(5).await;
    let saved = store_of(&h).entry(e.id).unwrap().unwrap();
    assert_eq!(
        (saved.start, saved.description.as_str()),
        (e.start - SignedDuration::from_mins(30), "b")
    );
    assert!(h.fake.methods().contains(&"update"));
}

#[tokio::test(start_paused = true)]
async fn edit_and_delete_follow_capabilities() {
    let mut h = Harness::new().await;
    h.add_account().await;
    let e = finished_entry(&mut h, "a").await;
    {
        let mut s = h.fake.state.lock().unwrap();
        s.capabilities.edit = false;
        s.capabilities.delete = false;
    }
    let mut edited = e.clone();
    edited.description = "b".into();
    h.send(Command::Change(Change::Edit {
        entry: edited,
        mode: None,
        linked: vec![],
    }));
    let Event::Notice(message) = h.event().await else {
        panic!()
    };
    assert!(
        message.ends_with("does not allow editing entries."),
        "{message}"
    );
    h.send(Command::Change(Change::Delete(e.id)));
    let Event::Notice(message) = h.event().await else {
        panic!()
    };
    assert!(
        message.ends_with("does not allow deleting entries."),
        "{message}"
    );
    assert_eq!(store_of(&h).entry(e.id).unwrap().unwrap().description, "a");
}

#[tokio::test(start_paused = true)]
async fn offline_delete_hides_at_once_and_syncs_later() {
    let mut h = Harness::new().await;
    h.add_account().await;
    let e = finished_entry(&mut h, "a").await;
    h.wait(|s| s.history.iter().any(|x| x.id == e.id)).await;
    h.fake.set_offline(true);
    h.send(Command::Change(Change::Delete(e.id)));
    h.wait(|s| s.history.iter().all(|x| x.id != e.id)).await;
    assert!(
        h.fake.remote().values().any(|r| r.description == "a"),
        "still at the provider"
    );
    h.fake.set_offline(false);
    h.send(Command::RetryNow);
    h.idle(60).await;
    assert!(h.fake.remote().is_empty());
    assert_eq!(store_of(&h).entry(e.id).unwrap(), None);
}

#[tokio::test(start_paused = true)]
async fn linked_changes_are_previewed_and_saved_together() {
    let mut h = Harness::new().await;
    h.add_account().await;
    let a = finished_entry(&mut h, "a").await;
    let b = finished_entry(&mut h, "b").await;
    // The provider reports that moving B's start also moves A's end.
    let new_start = b.start - SignedDuration::from_mins(10);
    h.fake.state.lock().unwrap().impact = vec![crate::provider::EntryChange {
        id: a.id,
        start: a.start,
        end: Some(new_start),
    }];
    let mut edited = b.clone();
    edited.start = new_start;
    h.send(Command::PreviewEdit {
        entry: edited.clone(),
        mode: None,
    });
    let Event::EditPreview(preview) = h.event().await else {
        panic!()
    };
    assert_eq!(preview.linked.len(), 1);
    assert_eq!(preview.linked[0].end, (a.end, Some(new_start)));
    assert_eq!(preview.overlap, None, "a linked change is not an overlap");
    // Saved with other linked changes than the provider reports now: refused.
    h.send(Command::Change(Change::Edit {
        entry: edited.clone(),
        mode: None,
        linked: vec![],
    }));
    let Event::Notice(message) = h.event().await else {
        panic!()
    };
    assert!(message.contains("check the edit again"), "{message}");
    h.send(Command::Change(Change::Edit {
        entry: edited,
        mode: None,
        linked: preview.linked,
    }));
    h.idle(5).await;
    let store = store_of(&h);
    assert_eq!(store.entry(b.id).unwrap().unwrap().start, new_start);
    assert_eq!(store.entry(a.id).unwrap().unwrap().end, Some(new_start));
}

#[tokio::test(start_paused = true)]
async fn preview_names_an_overlap() {
    let mut h = Harness::new().await;
    let a = finished_entry(&mut h, "first").await;
    let b = finished_entry(&mut h, "second").await;
    let mut edited = b.clone();
    edited.start = a.start;
    h.send(Command::PreviewEdit {
        entry: edited,
        mode: None,
    });
    let Event::EditPreview(preview) = h.event().await else {
        panic!()
    };
    let overlap = preview.overlap.unwrap();
    assert_eq!((overlap.label.as_str(), overlap.allowed), ("first", true));
    assert_eq!(overlap.adjusted.0, a.end.unwrap());
}

#[tokio::test(start_paused = true)]
async fn overlap_is_refused_where_the_mode_cannot_overlap() {
    let mut h = Harness::new().await;
    h.add_account().await;
    let a = finished_entry(&mut h, "first").await;
    let b = finished_entry(&mut h, "second").await;
    h.fake.state.lock().unwrap().no_overlap = true;
    let mut edited = b.clone();
    edited.start = a.start;
    h.send(Command::PreviewEdit {
        entry: edited.clone(),
        mode: None,
    });
    let Event::EditPreview(preview) = h.event().await else {
        panic!()
    };
    assert_eq!(preview.overlap.map(|o| o.allowed), Some(false));
    assert_eq!(
        (preview.start, preview.end),
        (edited.start, edited.end),
        "echoes its input"
    );
    h.send(Command::Change(Change::Edit {
        entry: edited,
        mode: None,
        linked: vec![],
    }));
    let Event::Notice(message) = h.event().await else {
        panic!()
    };
    assert!(
        message.contains("cannot record overlapping entries"),
        "{message}"
    );
    assert_eq!(store_of(&h).entry(b.id).unwrap().unwrap().start, b.start);
}

#[tokio::test(start_paused = true)]
async fn take_and_end_break_switch_and_resume_the_task() {
    let mut h = Harness::new().await;
    start_cmd(
        &h,
        StartRequest {
            client: Some("Acme".into()),
            project: Some("A".into()),
            description: "spec".into(),
            ..StartRequest::default()
        },
    );
    h.wait(|s| s.running.is_some()).await;
    h.idle(3600).await;
    let break_at = h.clock.now();
    h.send(Command::TakeBreak {
        break_type: "Lunch".into(),
        at: None,
    });
    let state = h
        .wait(|s| s.running.as_ref().is_some_and(TimeEntry::is_break))
        .await;
    let lunch = state.running.clone().unwrap();
    assert_eq!(lunch.start, break_at);
    assert_eq!(crate::breaks::name(&lunch), "Lunch");
    assert_eq!(state.last_end, Some(break_at));
    h.idle(35 * 60).await;
    let back = h.clock.now();
    h.send(Command::EndBreak { at: None });
    let state = h
        .wait(|s| s.running.as_ref().is_some_and(|r| !r.is_break()))
        .await;
    let resumed = state.running.clone().unwrap();
    assert_eq!(resumed.start, back);
    assert_eq!(
        (
            resumed.client.as_deref(),
            resumed.project.as_deref(),
            resumed.description.as_str()
        ),
        (Some("Acme"), Some("A"), "spec")
    );
    let ended = store_of(&h).entry(lunch.id).unwrap().unwrap();
    assert_eq!(ended.end, Some(back));
}

#[tokio::test(start_paused = true)]
async fn stop_during_break_leaves_nothing_running() {
    let mut h = Harness::new().await;
    start_cmd(
        &h,
        StartRequest {
            project: Some("A".into()),
            ..StartRequest::default()
        },
    );
    h.wait(|s| s.running.is_some()).await;
    h.idle(60).await;
    h.send(Command::TakeBreak {
        break_type: "Lunch".into(),
        at: None,
    });
    h.wait(|s| s.running.as_ref().is_some_and(TimeEntry::is_break))
        .await;
    h.idle(60).await;
    let stop_at = h.clock.now();
    h.send(Command::Stop { end: None });
    let state = h.wait(|s| s.running.is_none()).await;
    assert_eq!(state.last_end, Some(stop_at));
}

#[tokio::test(start_paused = true)]
async fn breaks_are_refused_without_work_or_support() {
    let fake = FakeProvider::new();
    fake.state.lock().unwrap().capabilities = Capabilities {
        breaks: false,
        ..Capabilities::default()
    };
    let mut h = Harness::start(tempfile::tempdir().unwrap(), fake, Arc::default()).await;
    // Local only: breaks supported, but nothing runs.
    h.send(Command::TakeBreak {
        break_type: "Break".into(),
        at: None,
    });
    let Event::Notice(message) = h.event().await else {
        panic!()
    };
    assert_eq!(message, "Nothing is running.");
    h.send(Command::EndBreak { at: None });
    let Event::Notice(message) = h.event().await else {
        panic!()
    };
    assert_eq!(message, "No break is running.");
    h.add_account().await;
    start_cmd(&h, StartRequest::default());
    h.wait(|s| s.running.is_some()).await;
    h.send(Command::TakeBreak {
        break_type: "Break".into(),
        at: None,
    });
    let Event::Notice(message) = h.event().await else {
        panic!()
    };
    assert!(message.contains("does not record breaks"), "{message}");
}

#[tokio::test(start_paused = true)]
async fn ending_a_break_without_earlier_work_just_stops_it() {
    let mut h = Harness::new().await;
    // A break pulled from the provider with no work before it.
    let lunch = crate::breaks::entry("Lunch", h.clock.now(), h.clock.now());
    h.send(Command::Change(Change::New {
        entry: lunch,
        mode: None,
    }));
    h.wait(|s| s.running.is_some()).await;
    h.idle(60).await;
    h.send(Command::EndBreak { at: None });
    h.wait(|s| s.running.is_none()).await;
}

#[tokio::test(start_paused = true)]
async fn start_again_refuses_a_break() {
    let mut h = Harness::new().await;
    let mut lunch = crate::breaks::entry("Lunch", h.clock.now(), h.clock.now());
    h.idle(60).await;
    lunch.end = Some(h.clock.now());
    let id = lunch.id;
    h.send(Command::Change(Change::New {
        entry: lunch,
        mode: None,
    }));
    h.wait(|s| s.last_end.is_some()).await;
    h.send(Command::StartAgain(id));
    let Event::Notice(message) = h.event().await else {
        panic!()
    };
    assert_eq!(message, "Use Take a break to start a break.");
}

// ---- harden-provider-sync ----

#[tokio::test(start_paused = true)]
async fn rate_limit_delays_sync_until_the_reset() {
    let mut h = Harness::new().await;
    h.add_account().await;
    h.fake.fail_next(
        "start",
        ProviderError::RateLimited {
            retry_after: Some(SignedDuration::from_mins(10)),
            message: "quota used up".into(),
        },
    );
    h.start_entry("a");
    let until = h.clock.now() + SignedDuration::from_mins(10);
    let state = h
        .wait(|s| matches!(s.connectivity, Connectivity::Delayed { .. }))
        .await;
    assert_eq!(
        state.connectivity,
        Connectivity::Delayed {
            provider: "Fake".into(),
            until,
            pending: 1
        }
    );
    h.fake.clear_calls();
    h.send(Command::Refresh);
    h.send(Command::RefreshCatalog);
    h.idle(5 * 60).await;
    h.send(Command::WindowOpened);
    h.send(Command::SystemWoke);
    h.send(Command::RetryNow);
    h.idle(4 * 60).await;
    assert_eq!(
        h.fake.methods(),
        Vec::<&str>::new(),
        "nothing sent while delayed"
    );
    h.wait(|s| matches!(s.connectivity, Connectivity::Delayed { .. }))
        .await;
    h.idle(2 * 60).await;
    let methods = h.fake.methods();
    for m in ["start", "list", "catalog"] {
        assert!(methods.contains(&m), "{m} after the reset: {methods:?}");
    }
    h.wait(|s| s.connectivity == Connectivity::Online).await;
}

#[tokio::test(start_paused = true)]
async fn activity_field_follows_the_cached_catalog() {
    let mut h = Harness::new().await;
    h.add_account().await;
    h.wait(|s| !s.capabilities.activities).await;
    // A hidden activity (e.g. from "Start again") is left out.
    start_cmd(
        &h,
        StartRequest {
            activity: Some("Design".into()),
            ..StartRequest::default()
        },
    );
    let state = h.wait(|s| s.running.is_some()).await;
    assert_eq!(state.running.as_ref().unwrap().activity, None);

    h.fake.set_catalog(Catalog {
        activities: vec![crate::model::Activity {
            id: "a-1".into(),
            name: "Design".into(),
            project_id: None,
            archived: false,
        }],
        ..Catalog::default()
    });
    h.send(Command::RefreshCatalog);
    h.wait(|s| s.capabilities.activities).await;
}
