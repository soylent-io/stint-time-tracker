//! The Toggl provider against wiremock fixtures written from Toggl's API v9
//! docs (`tests/fixtures/`, not recorded live).

use std::sync::{Arc, Mutex};

use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};
use tt_core::clock::Clock;
use tt_core::model::{AccountId, ORGANIZATION_KEY, RemoteRef, SyncMode, SyncTarget, TimeEntry};
use tt_core::provider::{DateRange, ErrorClass, Provider, ProviderError};
use tt_provider_toggl::Toggl;
use tt_provider_toggl::client::Quota;
use tt_provider_toggl::provider::{CREATED_WITH, credentials};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const WS: &str = "7100001";
const SIDE_WS: &str = "7100002";
const WEBSITE: &str = "5100001";
const DESIGN: &str = "4100001";
const ENTRY: &str = "3100001";
/// `Basic base64("token:api_token")`.
const AUTH: &str = "Basic dG9rZW46YXBpX3Rva2Vu";

fn text(name: &str) -> String {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).unwrap()
}

fn fixture(name: &str) -> Value {
    serde_json::from_str(&text(name)).unwrap()
}

fn respond(status: u16, name: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_json(fixture(name))
}

fn ws(rest: &str) -> String {
    format!("/api/v9/workspaces/{WS}/{rest}")
}

fn entry_path() -> String {
    ws(&format!("time_entries/{ENTRY}"))
}

async fn mock(server: &MockServer, m: &str, p: &str, resp: ResponseTemplate) {
    Mock::given(method(m))
        .and(path(p))
        .respond_with(resp)
        .mount(server)
        .await;
}

/// A server answering `/me` and `/me/workspaces` for token "token" only.
async fn server_with(workspaces: &str) -> MockServer {
    let server = MockServer::start().await;
    for (p, file) in [
        ("/api/v9/me", "me.json"),
        ("/api/v9/me/workspaces", workspaces),
    ] {
        Mock::given(method("GET"))
            .and(path(p))
            .and(header("authorization", AUTH))
            .respond_with(respond(200, file))
            .mount(&server)
            .await;
    }
    server
}

fn base(server: &MockServer) -> String {
    format!("{}/api/v9/", server.uri())
}

/// A wall clock moved only by the test.
struct FakeClock(Mutex<Timestamp>);

impl FakeClock {
    fn advance(&self, secs: i64) {
        let mut now = self.0.lock().unwrap();
        *now += SignedDuration::from_secs(secs);
    }
}

impl Clock for FakeClock {
    fn now(&self) -> Timestamp {
        *self.0.lock().unwrap()
    }
}

fn clock() -> Arc<FakeClock> {
    Arc::new(FakeClock(Mutex::new(at(1, 12, 0))))
}

/// A provider for `server` with `workspace` chosen at setup, and its clock.
fn provider_at(server: &MockServer, workspace: Option<&str>) -> (Toggl, Arc<FakeClock>) {
    let mut creds = credentials("token");
    if let Some(w) = workspace {
        creds.insert(ORGANIZATION_KEY.into(), w.into());
    }
    let clock = clock();
    (
        Toggl::with_base(&base(server), &creds, clock.clone()),
        clock,
    )
}

fn provider(server: &MockServer, workspace: Option<&str>) -> Toggl {
    provider_at(server, workspace).0
}

async fn setup() -> (MockServer, Toggl) {
    let server = server_with("workspaces_one.json").await;
    let p = provider(&server, Some(WS));
    (server, p)
}

fn at(d: u32, h: u32, m: u32) -> Timestamp {
    let month = if d == 30 { 11 } else { 12 };
    format!("2026-{month:02}-{d:02}T{h:02}:{m:02}:00Z")
        .parse()
        .unwrap()
}

fn target(remote: Option<&str>) -> SyncTarget {
    SyncTarget {
        remote: remote.map(RemoteRef::new),
        project_id: Some(WEBSITE.into()),
        activity_id: Some(DESIGN.into()),
        request_key: "op-1".into(),
        ..SyncTarget::new(AccountId::new(), SyncMode::Timer)
    }
}

fn entry(start: Timestamp, end: Option<Timestamp>) -> TimeEntry {
    let mut e = TimeEntry::started(start);
    e.end = end;
    e.description = "Design review".into();
    e
}

/// Bodies and queries of requests matching `method` and `path`.
async fn requests(server: &MockServer, m: &str, p: &str) -> Vec<(Value, String)> {
    server
        .received_requests()
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|r: &Request| r.method.as_str() == m && r.url.path() == p)
        .map(|r| {
            (
                serde_json::from_slice(&r.body).unwrap_or(Value::Null),
                r.url.query().unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

async fn bodies(server: &MockServer, m: &str, p: &str) -> Vec<Value> {
    requests(server, m, p)
        .await
        .into_iter()
        .map(|r| r.0)
        .collect()
}

async fn count(server: &MockServer) -> usize {
    server.received_requests().await.unwrap_or_default().len()
}

#[tokio::test]
async fn verify_one_workspace_offers_it() {
    let server = server_with("workspaces_one.json").await;
    let identity = provider(&server, None).verify().await.unwrap();
    assert_eq!(identity.person, "Ada Lovelace");
    let names: Vec<_> = identity
        .organizations
        .iter()
        .map(|o| (o.id.as_str(), o.name.as_str()))
        .collect();
    assert_eq!(names, [(WS, "Acme")]);

    // Once chosen, verify reports the workspace.
    let chosen = provider(&server, Some(WS)).verify().await.unwrap();
    assert_eq!(chosen.organization, "Acme");
    assert_eq!(chosen.organizations, []);
}

#[tokio::test]
async fn verify_several_workspaces_asks_for_a_choice_default_first() {
    let server = server_with("workspaces_two.json").await;
    let p = provider(&server, None);
    let identity = p.verify().await.unwrap();
    assert_eq!(identity.organization, "");
    let names: Vec<_> = identity
        .organizations
        .iter()
        .map(|o| o.name.as_str())
        .collect();
    assert_eq!(names, ["Side Projects", "Acme"], "default workspace first");
    // Without a choice, syncing asks for the credentials again.
    assert!(matches!(p.catalog().await, Err(ProviderError::Auth(_))));

    let chosen = provider(&server, Some(SIDE_WS)).verify().await.unwrap();
    assert_eq!(chosen.organization, "Side Projects");
    assert!(matches!(
        provider(&server, Some("1")).verify().await,
        Err(ProviderError::Auth(_))
    ));
}

#[tokio::test]
async fn verify_without_workspace_is_refused() {
    let server = MockServer::start().await;
    mock(&server, "GET", "/api/v9/me", respond(200, "me.json")).await;
    mock(
        &server,
        "GET",
        "/api/v9/me/workspaces",
        ResponseTemplate::new(200).set_body_json(json!([])),
    )
    .await;
    let err = provider(&server, None).verify().await.unwrap_err();
    assert!(err.message().contains("no workspace"), "{err}");
}

#[tokio::test]
async fn rejected_token_is_an_auth_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(403).set_body_string(text("forbidden.txt")))
        .mount(&server)
        .await;
    let p = Toggl::with_base(&base(&server), &credentials("bad"), clock());
    assert_eq!(
        p.verify().await,
        Err(ProviderError::Auth("Toggl rejected the API token".into()))
    );
    assert!(matches!(p.ping().await, Err(ProviderError::Auth(_))));
}

#[tokio::test]
async fn ping_reads_the_profile_unless_toggl_answered_just_now() {
    let server = server_with("workspaces_one.json").await;
    let (p, clock) = provider_at(&server, Some(WS));
    p.ping().await.unwrap();
    assert_eq!(count(&server).await, 1);
    p.ping().await.unwrap();
    assert_eq!(count(&server).await, 1, "a fresh answer is enough");
    clock.advance(61);
    p.ping().await.unwrap();
    assert_eq!(count(&server).await, 2);
}

async fn mount_catalog(server: &MockServer, tasks: &str) {
    mock(server, "GET", &ws("clients"), respond(200, "clients.json")).await;
    mock(
        server,
        "GET",
        &ws("projects"),
        respond(200, "projects.json"),
    )
    .await;
    mock(server, "GET", &ws("tasks"), respond(200, tasks)).await;
}

#[tokio::test]
async fn catalog_has_clients_projects_and_tasks() {
    let (server, p) = setup().await;
    mount_catalog(&server, "tasks.json").await;
    assert!(p.capabilities().activities, "unknown counts as yes");
    let catalog = p.catalog().await.unwrap();
    assert!(p.capabilities().activities);

    assert_eq!(catalog.clients[0].name, "Globex");
    assert!(catalog.clients[1].archived);
    let project = |name: &str| catalog.projects.iter().find(|p| p.name == name).unwrap();
    assert_eq!(project("Website").client_id.as_deref(), Some("8100001"));
    assert_eq!(project("Internal").client_id, None);
    assert!(project("Old Project").archived);

    let active = catalog.active();
    let tasks: Vec<_> = active
        .activities
        .iter()
        .map(|a| (a.name.as_str(), a.project_id.as_deref()))
        .collect();
    assert_eq!(
        tasks,
        [("Design", Some(WEBSITE)), ("Build", Some(WEBSITE))],
        "done tasks and tasks of archived projects are not offered"
    );

    // Archived items are requested too (names of old entries).
    assert_eq!(
        requests(&server, "GET", &ws("clients")).await[0].1,
        "status=both"
    );
    assert_eq!(
        requests(&server, "GET", &ws("projects")).await[0].1,
        "active=both&per_page=200&page=1"
    );
    assert_eq!(
        requests(&server, "GET", &ws("tasks")).await[0].1,
        "active=both&per_page=200&page=1"
    );
}

#[tokio::test]
async fn workspace_without_tasks_hides_activities() {
    for answer in [
        respond(200, "tasks_none.json"),
        ResponseTemplate::new(402).set_body_json(json!("Upgrade needed")),
        ResponseTemplate::new(403),
    ] {
        let (server, p) = setup().await;
        mock(&server, "GET", &ws("clients"), respond(200, "clients.json")).await;
        mock(
            &server,
            "GET",
            &ws("projects"),
            respond(200, "projects.json"),
        )
        .await;
        mock(&server, "GET", &ws("tasks"), answer).await;
        let catalog = p.catalog().await.unwrap();
        assert_eq!(catalog.activities, []);
        assert!(!p.capabilities().activities);
    }
}

#[tokio::test]
async fn refused_tasks_are_not_asked_again_for_a_day() {
    let server = server_with("workspaces_one.json").await;
    let (p, clock) = provider_at(&server, Some(WS));
    mock(&server, "GET", &ws("clients"), respond(200, "clients.json")).await;
    mock(
        &server,
        "GET",
        &ws("projects"),
        respond(200, "projects.json"),
    )
    .await;
    mock(&server, "GET", &ws("tasks"), ResponseTemplate::new(402)).await;
    p.catalog().await.unwrap();
    clock.advance(3600);
    p.catalog().await.unwrap();
    assert_eq!(requests(&server, "GET", &ws("tasks")).await.len(), 1);
    clock.advance(23 * 3600);
    p.catalog().await.unwrap();
    assert_eq!(requests(&server, "GET", &ws("tasks")).await.len(), 2);
}

#[tokio::test]
async fn providers_for_one_token_share_the_budget() {
    let server = MockServer::start().await;
    mock(
        &server,
        "GET",
        "/api/v9/me/time_entries",
        ResponseTemplate::new(200).set_body_json(json!([])),
    )
    .await;
    let (a, _clock) = provider_at(&server, Some(WS));
    let (b, _clock) = provider_at(&server, Some(WS));
    a.list(range()).await.unwrap();
    assert_eq!(b.client().remaining(Quota::User), 29);
}

#[tokio::test]
async fn catalog_pages_projects_and_tasks() {
    let (server, p) = setup().await;
    mock(
        &server,
        "GET",
        &ws("clients"),
        ResponseTemplate::new(200).set_body_json(Value::Null),
    )
    .await;
    let project =
        |id: usize| json!({"id": id, "name": format!("P{id}"), "client_id": null, "active": true});
    let first: Vec<_> = (1..=200).map(project).collect();
    for (page, items) in [("1", json!(first)), ("2", json!([project(201)]))] {
        Mock::given(method("GET"))
            .and(path(ws("projects")))
            .and(query_param("page", page))
            .respond_with(ResponseTemplate::new(200).set_body_json(items))
            .mount(&server)
            .await;
    }
    let task =
        |id: usize| json!({"id": id, "name": format!("T{id}"), "project_id": 1, "active": true});
    for (page, id) in [("1", 1), ("2", 2)] {
        Mock::given(method("GET"))
            .and(path(ws("tasks")))
            .and(query_param("page", page))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({"data": [task(id)], "total_count": 2})),
            )
            .mount(&server)
            .await;
    }
    let catalog = p.catalog().await.unwrap();
    assert_eq!(catalog.clients, []);
    assert_eq!(catalog.projects.len(), 201);
    assert_eq!(catalog.activities.len(), 2);
}

#[tokio::test]
async fn refused_catalog_route_names_the_operation() {
    let (server, p) = setup().await;
    mount_catalog(&server, "tasks.json").await;
    server.reset().await;
    mock(&server, "GET", &ws("clients"), ResponseTemplate::new(403)).await;
    mock(
        &server,
        "GET",
        &ws("projects"),
        respond(200, "projects.json"),
    )
    .await;
    mock(&server, "GET", &ws("tasks"), respond(200, "tasks.json")).await;
    assert_eq!(
        p.catalog().await.unwrap_err(),
        ProviderError::Rejected {
            status: 403,
            message: "Toggl does not permit listing clients in this workspace".into()
        }
    );
}

#[tokio::test]
async fn refused_write_with_a_reset_token_is_an_auth_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(403).set_body_string(text("forbidden.txt")))
        .mount(&server)
        .await;
    mock(&server, "PUT", &entry_path(), ResponseTemplate::new(403)).await;
    let p = provider(&server, Some(WS));
    let e = entry(at(30, 8, 0), Some(at(30, 9, 30)));
    assert!(matches!(
        p.stop(&e, &target(Some(ENTRY))).await,
        Err(ProviderError::Auth(_))
    ));
}

#[tokio::test]
async fn refused_write_stays_queued_when_the_token_check_gets_no_answer() {
    let server = MockServer::start().await;
    mock(&server, "GET", "/api/v9/me", ResponseTemplate::new(503)).await;
    mock(&server, "PUT", &entry_path(), ResponseTemplate::new(403)).await;
    let p = provider(&server, Some(WS));
    let e = entry(at(30, 8, 0), Some(at(30, 9, 30)));
    let err = p.stop(&e, &target(Some(ENTRY))).await.unwrap_err();
    assert_eq!(err.class(), ErrorClass::Retryable);
}

#[tokio::test]
async fn refused_write_with_a_valid_token_is_rejected() {
    let (server, p) = setup().await;
    mock(&server, "PUT", &entry_path(), ResponseTemplate::new(403)).await;
    let e = entry(at(30, 8, 0), Some(at(30, 9, 30)));
    let err = p.stop(&e, &target(Some(ENTRY))).await.unwrap_err();
    assert_eq!(err.class(), ErrorClass::NonRetryable);
    assert!(
        err.message().contains("does not permit stopping a timer"),
        "{err}"
    );
}

#[tokio::test]
async fn start_creates_a_running_entry_in_whole_utc_seconds() {
    let (server, p) = setup().await;
    mock(
        &server,
        "POST",
        &ws("time_entries"),
        respond(200, "entry_running.json"),
    )
    .await;
    let start = at(30, 8, 0) + SignedDuration::from_millis(750);
    let remote = p.start(&entry(start, None), &target(None)).await.unwrap();
    assert_eq!(remote.key, ENTRY);
    let sent = &requests(&server, "POST", &ws("time_entries")).await;
    assert_eq!(
        sent[0].0,
        json!({
            "created_with": CREATED_WITH,
            "workspace_id": 7_100_001,
            "project_id": 5_100_001,
            "task_id": 4_100_001,
            "description": "Design review",
            "start": "2026-11-30T08:00:00Z",
            "stop": null,
            "duration": -1,
        })
    );
    let auth = server.received_requests().await.unwrap()[0]
        .headers
        .get("authorization")
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    assert_eq!(auth, AUTH);
}

#[tokio::test]
async fn task_is_sent_only_with_a_project() {
    let (server, p) = setup().await;
    mock(
        &server,
        "POST",
        &ws("time_entries"),
        respond(200, "entry_running.json"),
    )
    .await;
    let no_project = SyncTarget {
        project_id: None,
        ..target(None)
    };
    p.start(&entry(at(30, 8, 0), None), &no_project)
        .await
        .unwrap();
    let sent = bodies(&server, "POST", &ws("time_entries")).await;
    assert_eq!(sent[0]["project_id"], Value::Null);
    assert_eq!(sent[0]["task_id"], Value::Null);

    let bad = SyncTarget {
        project_id: Some("not-a-number".into()),
        ..target(None)
    };
    let err = p.start(&entry(at(30, 8, 0), None), &bad).await.unwrap_err();
    assert_eq!(err.class(), ErrorClass::NonRetryable);
}

#[tokio::test]
async fn start_retry_after_a_lost_answer_adopts_the_running_entry() {
    let (server, p) = setup().await;
    mock(
        &server,
        "POST",
        &ws("time_entries"),
        ResponseTemplate::new(502),
    )
    .await;
    let e = entry(at(30, 8, 0), None);
    assert_eq!(
        p.start(&e, &target(None)).await.unwrap_err().class(),
        ErrorClass::Retryable
    );
    // The first attempt did create it.
    mock(
        &server,
        "GET",
        "/api/v9/me/time_entries/current",
        respond(200, "entry_running.json"),
    )
    .await;
    assert_eq!(p.start(&e, &target(None)).await.unwrap().key, ENTRY);
    assert_eq!(
        requests(&server, "POST", &ws("time_entries")).await.len(),
        1
    );

    // A different running entry is not ours: start it again.
    server.reset().await;
    mock(
        &server,
        "POST",
        &ws("time_entries"),
        ResponseTemplate::new(502),
    )
    .await;
    let other = entry(at(30, 9, 0), None);
    p.start(&other, &target(None)).await.unwrap_err();
    server.reset().await;
    mock(
        &server,
        "GET",
        "/api/v9/me/time_entries/current",
        ResponseTemplate::new(200).set_body_string("null"),
    )
    .await;
    let mut created = fixture("entry_running.json");
    created["id"] = json!(3_100_009);
    mock(
        &server,
        "POST",
        &ws("time_entries"),
        ResponseTemplate::new(200).set_body_json(created),
    )
    .await;
    assert_eq!(p.start(&other, &target(None)).await.unwrap().key, "3100009");
}

#[tokio::test]
async fn start_retry_treats_a_404_for_the_running_entry_as_none() {
    let (server, p) = setup().await;
    mock(
        &server,
        "POST",
        &ws("time_entries"),
        ResponseTemplate::new(503),
    )
    .await;
    let e = entry(at(30, 8, 0), None);
    p.start(&e, &target(None)).await.unwrap_err();
    server.reset().await;
    mock(
        &server,
        "GET",
        "/api/v9/me/time_entries/current",
        ResponseTemplate::new(404),
    )
    .await;
    mock(
        &server,
        "POST",
        &ws("time_entries"),
        respond(200, "entry_running.json"),
    )
    .await;
    assert_eq!(p.start(&e, &target(None)).await.unwrap().key, ENTRY);
}

#[tokio::test]
async fn invalid_stored_workspace_asks_for_credentials() {
    let server = server_with("workspaces_one.json").await;
    let p = provider(&server, Some("not-a-number"));
    assert!(matches!(p.verify().await, Err(ProviderError::Auth(m)) if m.contains("not valid")));
    assert!(matches!(p.catalog().await, Err(ProviderError::Auth(_))));
}

#[tokio::test]
async fn first_attempt_does_not_check_for_a_lost_answer() {
    let (server, p) = setup().await;
    mock(
        &server,
        "POST",
        &ws("time_entries"),
        respond(200, "entry_running.json"),
    )
    .await;
    p.start(&entry(at(30, 8, 0), None), &target(None))
        .await
        .unwrap();
    assert_eq!(count(&server).await, 1);
}

#[tokio::test]
async fn stop_sets_the_chosen_end() {
    let (server, p) = setup().await;
    mock(
        &server,
        "PUT",
        &entry_path(),
        respond(200, "entry_stopped.json"),
    )
    .await;
    let remote = p
        .stop(
            &entry(at(30, 8, 0), Some(at(30, 9, 30))),
            &target(Some(ENTRY)),
        )
        .await
        .unwrap();
    assert_eq!(remote.key, ENTRY);
    assert_eq!(
        bodies(&server, "PUT", &entry_path()).await,
        [
            json!({"workspace_id": 7_100_001, "start": "2026-11-30T08:00:00Z", "stop": "2026-11-30T09:30:00Z", "duration": 5400})
        ]
    );
}

#[tokio::test]
async fn stop_of_an_entry_deleted_in_toggl_creates_it_again() {
    let (server, p) = setup().await;
    mock(
        &server,
        "PUT",
        &entry_path(),
        ResponseTemplate::new(404).set_body_json(json!("Time entry not found")),
    )
    .await;
    let mut created = fixture("entry_stopped.json");
    created["id"] = json!(3_100_010);
    mock(
        &server,
        "POST",
        &ws("time_entries"),
        ResponseTemplate::new(200).set_body_json(created),
    )
    .await;
    let remote = p
        .stop(
            &entry(at(30, 8, 0), Some(at(30, 9, 30))),
            &target(Some(ENTRY)),
        )
        .await
        .unwrap();
    assert_eq!(remote.key, "3100010");
    let sent = bodies(&server, "POST", &ws("time_entries")).await;
    assert_eq!(sent[0]["stop"], json!("2026-11-30T09:30:00Z"));
    assert_eq!(sent[0]["duration"], json!(5400));
}

#[tokio::test]
async fn create_sends_a_completed_entry() {
    let (server, p) = setup().await;
    mock(
        &server,
        "POST",
        &ws("time_entries"),
        respond(200, "entry_stopped.json"),
    )
    .await;
    let remote = p
        .create(&entry(at(30, 8, 0), Some(at(30, 9, 30))), &target(None))
        .await
        .unwrap();
    assert_eq!(remote.key, ENTRY);
    assert_eq!(
        bodies(&server, "POST", &ws("time_entries")).await,
        [json!({
            "created_with": CREATED_WITH,
            "workspace_id": 7_100_001,
            "project_id": 5_100_001,
            "task_id": 4_100_001,
            "description": "Design review",
            "start": "2026-11-30T08:00:00Z",
            "stop": "2026-11-30T09:30:00Z",
            "duration": 5400,
        })]
    );
}

#[tokio::test]
async fn create_retry_after_a_lost_answer_finds_the_entry() {
    let (server, p) = setup().await;
    mock(
        &server,
        "POST",
        &ws("time_entries"),
        ResponseTemplate::new(504),
    )
    .await;
    let e = entry(at(30, 8, 0), Some(at(30, 9, 30)));
    p.create(&e, &target(None)).await.unwrap_err();
    mock(
        &server,
        "GET",
        "/api/v9/me/time_entries",
        ResponseTemplate::new(200).set_body_json(json!([fixture("entry_stopped.json")])),
    )
    .await;
    assert_eq!(p.create(&e, &target(None)).await.unwrap().key, ENTRY);
    assert_eq!(
        requests(&server, "GET", "/api/v9/me/time_entries").await[0].1,
        "start_date=2026-11-30T08%3A00%3A00Z&end_date=2026-11-30T08%3A00%3A01Z"
    );
    assert_eq!(
        requests(&server, "POST", &ws("time_entries")).await.len(),
        1
    );
}

#[tokio::test]
async fn update_sends_every_field() {
    let (server, p) = setup().await;
    mock(
        &server,
        "PUT",
        &entry_path(),
        respond(200, "entry_stopped.json"),
    )
    .await;
    let before = entry(at(30, 8, 0), Some(at(30, 9, 30)));
    let mut after = before.clone();
    after.start = at(30, 8, 15);
    after.description = "Design review (edited)".into();
    let t = SyncTarget {
        activity_id: None,
        ..target(Some(ENTRY))
    };
    assert_eq!(p.update(&before, &after, &t).await.unwrap().key, ENTRY);
    assert_eq!(
        bodies(&server, "PUT", &entry_path()).await,
        [json!({
            "workspace_id": 7_100_001,
            "project_id": 5_100_001,
            "task_id": null,
            "description": "Design review (edited)",
            "start": "2026-11-30T08:15:00Z",
            "stop": "2026-11-30T09:30:00Z",
            "duration": 4500,
        })]
    );

    // A running entry stays running.
    server.reset().await;
    mock(
        &server,
        "PUT",
        &entry_path(),
        respond(200, "entry_running.json"),
    )
    .await;
    let running = entry(at(30, 8, 0), None);
    p.update(&running, &running, &t).await.unwrap();
    let sent = bodies(&server, "PUT", &entry_path()).await;
    assert_eq!(
        (&sent[0]["stop"], &sent[0]["duration"]),
        (&Value::Null, &json!(-1))
    );
}

#[tokio::test]
async fn update_without_remote_or_of_a_deleted_entry_creates_it() {
    let (server, p) = setup().await;
    mock(&server, "PUT", &entry_path(), ResponseTemplate::new(404)).await;
    mock(
        &server,
        "POST",
        &ws("time_entries"),
        respond(200, "entry_stopped.json"),
    )
    .await;
    let e = entry(at(30, 8, 0), Some(at(30, 9, 30)));
    p.update(&e, &e, &target(Some(ENTRY))).await.unwrap();
    p.update(&e, &e, &target(None)).await.unwrap();
    assert_eq!(
        requests(&server, "POST", &ws("time_entries")).await.len(),
        2
    );
}

#[tokio::test]
async fn delete_removes_the_entry_and_tolerates_gone_ones() {
    let (server, p) = setup().await;
    mock(&server, "DELETE", &entry_path(), ResponseTemplate::new(200)).await;
    let e = entry(at(30, 8, 0), Some(at(30, 9, 30)));
    p.delete(&e, &target(Some(ENTRY))).await.unwrap();
    assert_eq!(requests(&server, "DELETE", &entry_path()).await.len(), 1);
    p.delete(&e, &target(None)).await.unwrap();
    assert_eq!(count(&server).await, 1, "nothing to delete without remote");

    server.reset().await;
    mock(&server, "DELETE", &entry_path(), ResponseTemplate::new(404)).await;
    p.delete(&e, &target(Some(ENTRY))).await.unwrap();
}

#[tokio::test]
async fn list_maps_entries_of_the_workspace_overlapping_the_range() {
    let (server, p) = setup().await;
    mock(
        &server,
        "GET",
        "/api/v9/me/time_entries",
        respond(200, "time_entries.json"),
    )
    .await;
    let range = DateRange::new(at(1, 0, 0), at(2, 0, 0));
    let listed = p.list(range).await.unwrap();
    let keys: Vec<_> = listed.iter().map(|e| e.remote.key.as_str()).collect();
    assert_eq!(
        keys,
        ["3100003", "3100002", "3100005", "3100007"],
        "other workspace and entries before the range are left out"
    );
    let running = &listed[0];
    assert_eq!((running.start, running.end), (at(1, 13, 0), None));
    assert_eq!(running.project_id.as_deref(), Some("5100002"));
    assert_eq!(running.activity_id, None);
    let done = &listed[1];
    assert_eq!(done.end, Some(at(1, 10, 30)));
    assert_eq!(
        (done.project_id.as_deref(), done.activity_id.as_deref()),
        (Some(WEBSITE), Some(DESIGN))
    );
    assert_eq!(done.description, "Design review");
    assert!(listed[3].deleted);
    assert_eq!(listed[3].description, "");
    // Entries starting a day before the range are fetched (overlaps).
    assert_eq!(
        requests(&server, "GET", "/api/v9/me/time_entries").await[0].1,
        "start_date=2026-11-30T00%3A00%3A00Z&end_date=2026-12-02T00%3A00%3A00Z"
    );
}

#[tokio::test]
async fn list_pages_past_toggls_1000_entry_limit() {
    let (server, p) = setup().await;
    let base = fixture("entry_stopped.json");
    let item = |id: u64, start: Timestamp| {
        let mut e = base.clone();
        e["id"] = json!(id);
        e["start"] = json!(start.to_string());
        e["stop"] = json!((start + SignedDuration::from_secs(60)).to_string());
        e["duration"] = json!(60);
        e
    };
    let first: Vec<_> = (0..1000u32)
        .map(|i| {
            item(
                u64::from(i) + 1,
                at(1, 12, 0) - SignedDuration::from_mins(i64::from(i)),
            )
        })
        .collect();
    let oldest = at(1, 12, 0) - SignedDuration::from_mins(999);
    Mock::given(method("GET"))
        .and(path("/api/v9/me/time_entries"))
        .and(query_param("end_date", "2026-12-02T00:00:00Z"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!(first)))
        .mount(&server)
        .await;
    let cursor = (oldest + SignedDuration::from_secs(1))
        .strftime("%Y-%m-%dT%H:%M:%SZ")
        .to_string();
    Mock::given(method("GET"))
        .and(path("/api/v9/me/time_entries"))
        .and(query_param("end_date", cursor.as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            item(1000, oldest),
            item(2000, oldest - SignedDuration::from_mins(5))
        ])))
        .mount(&server)
        .await;
    let listed = p
        .list(DateRange::new(at(30, 0, 0), at(2, 0, 0)))
        .await
        .unwrap();
    assert_eq!(listed.len(), 1001);
}

#[tokio::test]
async fn list_matches_local_entries_to_the_second() {
    let (server, p) = setup().await;
    mock(
        &server,
        "GET",
        "/api/v9/me/time_entries",
        respond(200, "time_entries.json"),
    )
    .await;
    let listed = p
        .list(DateRange::new(at(1, 0, 0), at(2, 0, 0)))
        .await
        .unwrap();
    let local = entry(
        at(1, 9, 0) + SignedDuration::from_millis(400),
        Some(at(1, 10, 30)),
    );
    assert!(p.matches_local(&local, &target(Some("3100002")), &listed[1]));
}

// --- Request budget ---

/// Every request answers 200 with Toggl's quota headers.
async fn quota_server(remaining: &str, resets_in: &str) -> (MockServer, Toggl, Arc<FakeClock>) {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!([]))
                .insert_header("X-Toggl-Quota-Remaining", remaining)
                .insert_header("X-Toggl-Quota-Resets-In", resets_in),
        )
        .mount(&server)
        .await;
    let (p, clock) = provider_at(&server, Some(WS));
    (server, p, clock)
}

fn range() -> DateRange {
    DateRange::new(at(1, 0, 0), at(2, 0, 0))
}

#[tokio::test]
async fn pulls_stop_before_the_free_quota_and_leave_room_for_pushes() {
    let server = MockServer::start().await;
    mock(
        &server,
        "GET",
        "/api/v9/me/time_entries",
        ResponseTemplate::new(200).set_body_json(json!([])),
    )
    .await;
    let (p, clock) = provider_at(&server, Some(WS));
    for _ in 0..25 {
        p.list(range()).await.unwrap();
    }
    let err = p.list(range()).await.unwrap_err();
    assert_eq!(err.class(), ErrorClass::Retryable);
    assert!(err.message().starts_with("Syncing delayed"), "{err}");
    assert_eq!(count(&server).await, 25, "refused without a request");
    assert_eq!(p.client().remaining(Quota::User), 5);
    // Workspace requests have their own quota.
    assert_eq!(p.client().remaining(Quota::Workspace), 30);

    // After an hour the window has room again.
    clock.advance(3600);
    p.list(range()).await.unwrap();
}

#[tokio::test]
async fn quota_headers_correct_the_budget() {
    let (server, p, clock) = quota_server("5", "600").await;
    p.list(range()).await.unwrap();
    assert_eq!(p.client().remaining(Quota::User), 5);
    // Only pushes may use the last five.
    assert!(p.list(range()).await.is_err());
    assert_eq!(count(&server).await, 1);
    clock.advance(600);
    assert_eq!(p.client().remaining(Quota::User), 29);
    p.list(range()).await.unwrap();
}

#[tokio::test]
async fn paid_plan_quota_raises_the_limit() {
    let (_server, p, _clock) = quota_server("239", "3599").await;
    p.list(range()).await.unwrap();
    assert_eq!(p.client().remaining(Quota::User), 239);
}

#[tokio::test]
async fn exhausted_quota_delays_syncing_until_reset_and_keeps_changes_queued() {
    let server = MockServer::start().await;
    mock(
        &server,
        "POST",
        &ws("time_entries"),
        ResponseTemplate::new(402)
            .set_body_string(text("quota_exceeded.txt"))
            .insert_header("X-Toggl-Quota-Remaining", "0")
            .insert_header("X-Toggl-Quota-Resets-In", "754"),
    )
    .await;
    let (p, clock) = provider_at(&server, Some(WS));
    let e = entry(at(30, 8, 0), None);
    let err = p.start(&e, &target(None)).await.unwrap_err();
    assert_eq!(err.class(), ErrorClass::Retryable, "stays queued");
    assert_eq!(
        err.message(),
        "Syncing delayed: Toggl's hourly API request limit is reached; Stint tries again in about 13 min"
    );
    // Retries before the reset do not reach Toggl.
    clock.advance(300);
    let err = p.start(&e, &target(None)).await.unwrap_err();
    assert!(err.message().ends_with("about 8 min"), "{err}");
    assert_eq!(count(&server).await, 1);

    // After the reset syncing resumes.
    clock.advance(454);
    server.reset().await;
    mock(
        &server,
        "GET",
        "/api/v9/me/time_entries/current",
        ResponseTemplate::new(200).set_body_string("null"),
    )
    .await;
    mock(
        &server,
        "POST",
        &ws("time_entries"),
        respond(200, "entry_running.json"),
    )
    .await;
    assert_eq!(p.start(&e, &target(None)).await.unwrap().key, ENTRY);
}

#[tokio::test]
async fn requests_that_never_reach_toggl_do_not_use_the_budget() {
    // Port 1 (tcpmux) is closed on test machines: the connection is refused.
    let mut creds = credentials("token");
    creds.insert(ORGANIZATION_KEY.into(), WS.into());
    let p = Toggl::with_base("http://127.0.0.1:1/api/v9/", &creds, clock());
    for _ in 0..40 {
        assert!(p.ping().await.unwrap_err().is_network());
    }
    assert_eq!(p.client().remaining(Quota::User), 30);
}

#[tokio::test]
async fn ping_is_not_held_back_by_the_pull_reserve() {
    let (server, p, clock) = quota_server("5", "600").await;
    p.list(range()).await.unwrap();
    clock.advance(61);
    assert!(p.list(range()).await.is_err());
    p.ping().await.unwrap();
    assert_eq!(count(&server).await, 2, "ping sent a request");
}

#[tokio::test]
async fn rate_limit_backs_off() {
    let server = MockServer::start().await;
    mock(
        &server,
        "GET",
        "/api/v9/me/time_entries",
        ResponseTemplate::new(429),
    )
    .await;
    let (p, clock) = provider_at(&server, Some(WS));
    let err = p.list(range()).await.unwrap_err();
    assert_eq!(err.class(), ErrorClass::Retryable);
    assert!(p.list(range()).await.is_err());
    assert_eq!(count(&server).await, 1);
    clock.advance(120);
    assert!(p.list(range()).await.is_err());
    assert_eq!(count(&server).await, 2, "tries again after two minutes");
}
