//! Account setup and the sync engine with the Clockify provider against
//! wiremock (fixtures from Clockify's docs): verify, pick a workspace, save,
//! load the catalog, then start and stop an entry through core.

use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use futures::{Stream, StreamExt};
use serde_json::{Value, json};
use tt_core::model::{ORGANIZATION_KEY, ProviderKind, SyncMode, SyncState};
use tt_core::provider::Credentials;
use tt_core::registry::ProviderRegistry;
use tt_core::secrets::{MemorySecrets, SecretStore};
use tt_core::settings::SettingsStore;
use tt_core::timer::StartRequest;
use tt_core::worker::{AppState, Command, CoreConfig, Event, run};
use tt_provider_clockify::provider::credentials;
use tt_provider_clockify::{Clockify, Hosts, KIND};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const WS: &str = "64a687e29ae1f428e7ebe303";
const USER: &str = "5a0ab5acb07987125438b60f";
const KEY: &str = "clockify-test-key-7f3a";

fn fixture(name: &str) -> Value {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

async fn mock(server: &MockServer, m: &str, p: &str, body: Value, status: u16) {
    Mock::given(method(m))
        .and(path(p))
        .respond_with(ResponseTemplate::new(status).set_body_json(body))
        .mount(server)
        .await;
}

/// A Clockify workspace "Acme" in the global region.
async fn clockify() -> MockServer {
    let server = MockServer::start().await;
    let ws = |rest: &str| format!("/api/v1/workspaces/{WS}{rest}");
    mock(&server, "GET", "/api/v1/user", fixture("user.json"), 200).await;
    mock(
        &server,
        "GET",
        "/api/v1/workspaces",
        fixture("workspaces.json"),
        200,
    )
    .await;
    mock(&server, "GET", &ws(""), fixture("workspace.json"), 200).await;
    mock(
        &server,
        "GET",
        &ws("/clients"),
        fixture("clients.json"),
        200,
    )
    .await;
    mock(
        &server,
        "GET",
        &ws("/projects"),
        fixture("projects.json"),
        200,
    )
    .await;
    let entries = ws(&format!("/user/{USER}/time-entries"));
    mock(&server, "GET", &entries, json!([]), 200).await;
    mock(
        &server,
        "POST",
        &ws("/time-entries"),
        fixture("entry_running.json"),
        201,
    )
    .await;
    mock(
        &server,
        "PUT",
        &ws("/time-entries/6a0ab5acb07987125438c001"),
        fixture("entry_stopped.json"),
        200,
    )
    .await;
    server
}

struct Harness {
    events: Pin<Box<dyn Stream<Item = Event> + Send>>,
    tx: tokio::sync::mpsc::UnboundedSender<Command>,
    state: AppState,
}

impl Harness {
    async fn event(&mut self) -> Event {
        loop {
            match tokio::time::timeout(Duration::from_secs(20), self.events.next()).await {
                Ok(Some(Event::State(s))) => self.state = *s,
                Ok(Some(e)) => return e,
                other => panic!("no event: {other:?}"),
            }
        }
    }

    async fn quit(&mut self) {
        self.tx.send(Command::Quit).unwrap();
        while let Some(e) = self.events.next().await {
            if matches!(e, Event::Stopped) {
                break;
            }
        }
    }

    async fn wait(&mut self, what: &str, f: impl Fn(&AppState) -> bool) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        while !f(&self.state) {
            match tokio::time::timeout_at(deadline, self.events.next()).await {
                Ok(Some(Event::State(s))) => self.state = *s,
                Ok(Some(_)) => {}
                other => panic!("{what} not reached ({other:?}); state: {:#?}", self.state),
            }
        }
    }
}

/// A core worker with Clockify at `server`, files in `dir`.
async fn start_core(
    server: &MockServer,
    dir: &tempfile::TempDir,
    secrets: Arc<MemorySecrets>,
) -> Harness {
    let uri = server.uri();
    let registry = ProviderRegistry::new().with(KIND, move |c: Credentials| {
        Arc::new(Clockify::new(Hosts::local(&uri), &c))
    });
    let mut config = CoreConfig::new(
        SettingsStore::new(dir.path().join("settings.toml")),
        Some(dir.path().join("stint.db")),
        registry,
        secrets,
    );
    config.watch_network = false;
    let mut events: Pin<Box<dyn Stream<Item = Event> + Send>> = Box::pin(run(config));
    let Some(Event::Ready(tx)) = events.next().await else {
        panic!("first event must be Ready");
    };
    Harness {
        events,
        tx,
        state: AppState::default(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn add_account_then_start_and_stop() {
    let server = clockify().await;
    let dir = tempfile::tempdir().unwrap();
    let secrets = Arc::new(MemorySecrets::default());
    let mut h = start_core(&server, &dir, secrets.clone()).await;
    let kind = ProviderKind::new(KIND);

    // Verify offers the key's workspaces.
    h.tx.send(Command::VerifyCredentials {
        kind: kind.clone(),
        credentials: credentials(KEY),
    })
    .unwrap();
    let Event::Verified {
        result: Ok(identity),
        ..
    } = h.event().await
    else {
        panic!("not verified");
    };
    assert_eq!(identity.organizations.len(), 2);
    assert!(h.state.accounts.is_empty(), "verification saves nothing");

    // Picking Acme saves the account (as the connect flow does).
    let mut creds = credentials(KEY);
    creds.insert(
        ORGANIZATION_KEY.into(),
        identity.organizations[0].id.clone(),
    );
    h.tx.send(Command::AddAccount {
        kind: kind.clone(),
        credentials: creds,
        identity: tt_core::model::Identity {
            person: identity.person.clone(),
            organization: identity.organizations[0].name.clone(),
            ..Default::default()
        },
        default_sync_mode: SyncMode::Timer,
        replace: None,
    })
    .unwrap();
    let Event::AccountSaved(id) = h.event().await else {
        panic!("account not saved");
    };
    assert!(secrets.contains(id));
    assert!(
        secrets
            .load(id)
            .unwrap()
            .is_some_and(|c| c.get("api_key").map(String::as_str) == Some(KEY))
    );
    h.wait("catalog", |s| {
        s.current == Some(id) && s.catalog.project_by_name("Website").is_some()
    })
    .await;
    assert_eq!(h.state.provider_name, "Clockify");
    assert_eq!(
        h.state.capabilities.required_fields,
        [tt_core::provider::RequiredField::Project]
    );

    // Start and stop through the engine.
    h.tx.send(Command::Start {
        request: StartRequest {
            client: None,
            project: Some("Website".into()),
            activity: Some("Design".into()),
            description: "Design review".into(),
            start: None,
        },
        mode: None,
    })
    .unwrap();
    // Stop only once the start is at Clockify (otherwise core sends one create).
    h.wait("running and synced", |s| {
        s.running
            .as_ref()
            .is_some_and(|e| e.targets.iter().any(|t| t.state == SyncState::Synced))
    })
    .await;
    h.tx.send(Command::Stop { end: None }).unwrap();
    h.wait("stopped and synced", |s| {
        s.running.is_none()
            && s.history.first().is_some_and(|e| {
                e.end.is_some() && e.targets.iter().all(|t| t.state == SyncState::Synced)
            })
    })
    .await;
    let reqs = server.received_requests().await.unwrap();
    let post = reqs
        .iter()
        .find(|r| r.method.as_str() == "POST")
        .expect("start sent");
    let body: Value = serde_json::from_slice(&post.body).unwrap();
    assert_eq!(body["projectId"], "5b641568b07987035750505e");
    assert_eq!(body["taskId"], "57a687e29ae1f428e7ebe107");
    assert!(body.get("end").is_none());
    let put = reqs
        .iter()
        .find(|r| r.method.as_str() == "PUT")
        .expect("stop sent");
    let body: Value = serde_json::from_slice(&put.body).unwrap();
    assert!(body["end"].is_string());

    h.quit().await;
    assert_no_file_holds_the_key(&dir);
}

/// The key is in the credential store only.
fn assert_no_file_holds_the_key(dir: &tempfile::TempDir) {
    for entry in std::fs::read_dir(dir.path()).unwrap() {
        let p = entry.unwrap().path();
        let bytes = std::fs::read(&p).unwrap_or_default();
        assert!(
            !String::from_utf8_lossy(&bytes).contains(KEY),
            "API key found in {}",
            p.display()
        );
    }
}
