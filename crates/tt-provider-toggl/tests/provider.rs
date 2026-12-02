//! The Toggl provider against wiremock fixtures (`tests/fixtures/`, recorded
//! live from the Toggl 2.0 API with personal data replaced, see README).

use std::sync::{Arc, Mutex};

use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};
use tt_core::clock::Clock;
use tt_core::model::{
    AccountId, ORGANIZATION_KEY, RemoteRef, Rgb, SyncMode, SyncTarget, TimeEntry,
};
use tt_core::provider::{DateRange, ErrorClass, Provider, ProviderError};
use tt_provider_toggl::Toggl;
use tt_provider_toggl::provider::credentials;
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const ORG: &str = "9001";
const WS: &str = "4200001";
const SIDE_WS: &str = "4200002";
/// The stored workspace choice `org:ws`.
const CHOICE: &str = "9001:4200001";
const WEBSITE: &str = "501";
const DESIGN: &str = "601";
const RUNNING: &str = "801";
const STOPPED: &str = "802";
const AUTH: &str = "Bearer token";

fn fixture(name: &str) -> Value {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn respond(status: u16, name: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_json(fixture(name))
}

/// An empty page.
fn no_items() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({"page": 1, "per_page": 100, "data": []}))
}

fn ws(rest: &str) -> String {
    format!("/api/organizations/{ORG}/workspaces/{WS}/{rest}")
}

fn entry_path(id: &str) -> String {
    ws(&format!("time-entries/{id}"))
}

async fn mock(server: &MockServer, m: &str, p: &str, resp: ResponseTemplate) {
    Mock::given(method(m))
        .and(path(p))
        .respond_with(resp)
        .mount(server)
        .await;
}

/// A server answering the verify calls for key "token" only.
async fn server_with(workspaces: &str) -> MockServer {
    let server = MockServer::start().await;
    for (p, file) in [
        ("/api/organizations", "organizations.json"),
        ("/api/workspaces", workspaces),
        ("/api/users/me/settings", "settings.json"),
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
    format!("{}/api/", server.uri())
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

/// Key "token" with `choice` made at setup.
fn creds(choice: Option<&str>) -> tt_core::provider::Credentials {
    let mut creds = credentials("token");
    if let Some(c) = choice {
        creds.insert(ORGANIZATION_KEY.into(), c.into());
    }
    creds
}

/// A provider for `server` with `choice` made at setup, and its clock.
fn provider_at(server: &MockServer, choice: Option<&str>) -> (Toggl, Arc<FakeClock>) {
    let clock = clock();
    (
        Toggl::with_base(&base(server), &creds(choice), clock.clone()),
        clock,
    )
}

fn provider(server: &MockServer, choice: Option<&str>) -> Toggl {
    provider_at(server, choice).0
}

async fn setup() -> (MockServer, Toggl) {
    let server = server_with("workspaces_one.json").await;
    let p = provider(&server, Some(CHOICE));
    (server, p)
}

fn at(d: u32, h: u32, m: u32) -> Timestamp {
    let month = if d == 30 { 11 } else { 12 };
    format!("2026-{month:02}-{d:02}T{h:02}:{m:02}:00Z")
        .parse()
        .unwrap()
}

fn range() -> DateRange {
    DateRange::new(at(1, 0, 0), at(2, 0, 0))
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
    e.description = "Homepage".into();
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
    assert_eq!(
        identity.person, "Acme",
        "the organization (no API gives the name)"
    );
    let names: Vec<_> = identity
        .organizations
        .iter()
        .map(|o| (o.id.as_str(), o.name.as_str()))
        .collect();
    assert_eq!(names, [(CHOICE, "Acme Studio")]);
    assert_eq!(
        requests(&server, "GET", "/api/users/me/settings")
            .await
            .len(),
        0,
        "nothing to order"
    );

    // Once chosen, verify reports the workspace.
    let chosen = provider(&server, Some(CHOICE)).verify().await.unwrap();
    assert_eq!(
        (chosen.person.as_str(), chosen.organization.as_str()),
        ("Acme", "Acme Studio")
    );
    assert_eq!(chosen.organizations, []);
}

#[tokio::test]
async fn verify_several_workspaces_asks_for_a_choice_current_first() {
    let server = server_with("workspaces_two.json").await;
    let p = provider(&server, None);
    let identity = p.verify().await.unwrap();
    assert_eq!(identity.organization, "");
    let names: Vec<_> = identity
        .organizations
        .iter()
        .map(|o| (o.id.as_str(), o.name.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            (format!("{ORG}:{SIDE_WS}").as_str(), "Side Projects"),
            (CHOICE, "Acme Studio")
        ],
        "current workspace first"
    );
    // Without a choice, syncing asks for the credentials again.
    assert!(matches!(p.catalog().await, Err(ProviderError::Auth(_))));

    let side = format!("{ORG}:{SIDE_WS}");
    let chosen = provider(&server, Some(&side)).verify().await.unwrap();
    assert_eq!(chosen.organization, "Side Projects");
    for gone in ["9001:1", "1:4200001"] {
        assert!(matches!(
            provider(&server, Some(gone)).verify().await,
            Err(ProviderError::Auth(_))
        ));
    }
}

#[tokio::test]
async fn verify_names_the_organization_of_each_workspace_when_several() {
    let server = MockServer::start().await;
    mock(
        &server,
        "GET",
        "/api/organizations",
        ResponseTemplate::new(200)
            .set_body_json(json!([{"id": 1, "name": "Acme"}, {"id": 2, "name": "Globex"}])),
    )
    .await;
    mock(
        &server,
        "GET",
        "/api/workspaces",
        ResponseTemplate::new(200).set_body_json(json!([
            {"id": 10, "organization_id": 1, "name": "Main"},
            {"id": 20, "organization_id": 2, "name": "Main"}
        ])),
    )
    .await;
    mock(
        &server,
        "GET",
        "/api/users/me/settings",
        ResponseTemplate::new(200).set_body_json(json!({"current_workspace_id": null})),
    )
    .await;
    let identity = provider(&server, None).verify().await.unwrap();
    let names: Vec<_> = identity
        .organizations
        .iter()
        .map(|o| o.name.as_str())
        .collect();
    assert_eq!(names, ["Main (Acme)", "Main (Globex)"]);
    assert_eq!(
        identity.person, "Toggl",
        "each choice names its organization"
    );
}

#[tokio::test]
async fn verify_without_workspace_is_refused() {
    let server = MockServer::start().await;
    mock(
        &server,
        "GET",
        "/api/organizations",
        ResponseTemplate::new(200).set_body_json(json!([])),
    )
    .await;
    mock(
        &server,
        "GET",
        "/api/workspaces",
        ResponseTemplate::new(200).set_body_json(json!([])),
    )
    .await;
    mock(
        &server,
        "GET",
        "/api/users/me/settings",
        respond(200, "settings.json"),
    )
    .await;
    let err = provider(&server, None).verify().await.unwrap_err();
    assert!(err.message().contains("no workspace"), "{err}");
}

#[tokio::test]
async fn rejected_key_is_an_auth_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(respond(401, "unauthorized.json"))
        .mount(&server)
        .await;
    let p = Toggl::with_base(&base(&server), &credentials("bad"), clock());
    assert_eq!(
        p.verify().await,
        Err(ProviderError::Auth(
            "Toggl rejected the API key (wrong, revoked or expired)".into()
        ))
    );
    assert!(matches!(p.ping().await, Err(ProviderError::Auth(_))));
    // An expired key later: syncing asks for a new one.
    let p = provider(&server, Some(CHOICE));
    assert!(matches!(p.list(range()).await, Err(ProviderError::Auth(_))));
}

#[tokio::test]
async fn ping_reads_the_settings_unless_toggl_answered_just_now() {
    let server = server_with("workspaces_one.json").await;
    let (p, clock) = provider_at(&server, Some(CHOICE));
    p.ping().await.unwrap();
    assert_eq!(count(&server).await, 1);
    p.ping().await.unwrap();
    assert_eq!(count(&server).await, 1, "a fresh answer is enough");
    clock.advance(61);
    p.ping().await.unwrap();
    assert_eq!(count(&server).await, 2);
}

fn clients_path() -> String {
    format!("/api/workspaces/{WS}/clients")
}

async fn mount_catalog(server: &MockServer, tasks: &str) {
    mock(server, "GET", &clients_path(), respond(200, "clients.json")).await;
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
async fn catalog_has_clients_projects_and_project_tasks() {
    let (server, p) = setup().await;
    mount_catalog(&server, "tasks.json").await;
    assert!(p.capabilities().activities, "unknown counts as yes");
    let catalog = p.catalog().await.unwrap();
    assert!(p.capabilities().activities);

    assert_eq!(catalog.clients[0].name, "Globex");
    assert!(catalog.clients[1].archived);
    let project = |name: &str| catalog.projects.iter().find(|p| p.name == name);
    assert_eq!(
        project("Mobile app").unwrap().client_id.as_deref(),
        Some("301")
    );
    assert_eq!(project("Website").unwrap().color, Rgb::parse("#2da608"));
    assert!(catalog.clients.iter().all(|c| c.color.is_none()));
    assert_eq!(project("Website").unwrap().client_id, None);
    assert!(project("Old site").unwrap().archived);
    assert!(
        project("Project template").is_none(),
        "templates are left out"
    );

    let tasks: Vec<_> = catalog
        .activities
        .iter()
        .map(|a| (a.name.as_str(), a.project_id.as_deref(), a.archived))
        .collect();
    assert_eq!(
        tasks,
        [
            ("Design", Some(WEBSITE), false),
            ("Build", Some("502"), false),
            ("Done thing", Some(WEBSITE), true),
            ("Finished", Some("502"), true)
        ],
        "tasks without a project are left out; archived and done ones are archived"
    );

    // Archived and completed projects are requested too (names of old entries).
    assert_eq!(
        requests(&server, "GET", &clients_path()).await[0].1,
        "per_page=100&page=1"
    );
    assert_eq!(
        requests(&server, "GET", &ws("projects")).await[0].1,
        "archived=&completed=&per_page=100&page=1"
    );
    assert_eq!(
        requests(&server, "GET", &ws("tasks")).await[0].1,
        "disable_aggregations=true&archived=&include_project_completed=true&per_page=100&page=1"
    );
}

#[tokio::test]
async fn only_project_tasks_are_activities() {
    let (server, p) = setup().await;
    mount_catalog(&server, "tasks_none.json").await;
    let catalog = p.catalog().await.unwrap();
    assert_eq!(catalog.activities, []);

    // Only tasks without a project: still none.
    server.reset().await;
    mock(&server, "GET", &clients_path(), no_items()).await;
    mock(&server, "GET", &ws("projects"), no_items()).await;
    mock(
        &server,
        "GET",
        &ws("tasks"),
        ResponseTemplate::new(200).set_body_json(json!({"page": 1, "per_page": 100, "total": 1,
            "data": [{"id": 1, "name": "Inbox", "project_id": null}]})),
    )
    .await;
    assert_eq!(p.catalog().await.unwrap().activities, []);

    // Only archived project tasks: kept in the catalog, so entries still name their task.
    server.reset().await;
    mock(&server, "GET", &clients_path(), no_items()).await;
    mock(
        &server,
        "GET",
        &ws("projects"),
        respond(200, "projects.json"),
    )
    .await;
    mock(
        &server,
        "GET",
        &ws("tasks"),
        ResponseTemplate::new(200).set_body_json(json!({"page": 1, "per_page": 100, "total": 1,
            "data": [{"id": 1, "name": "Old", "project_id": 501, "archived_at": "2026-11-01T08:00:00Z"}]})),
    )
    .await;
    assert_eq!(p.catalog().await.unwrap().activities.len(), 1);
}

#[tokio::test]
async fn providers_for_one_key_share_the_budget() {
    let server = MockServer::start().await;
    mock(&server, "GET", &ws("time-entries"), no_items()).await;
    let (a, _clock) = provider_at(&server, Some(CHOICE));
    let (b, _clock) = provider_at(&server, Some(CHOICE));
    a.list(range()).await.unwrap();
    assert_eq!(b.client().remaining(), 29);
}

#[tokio::test]
async fn catalog_pages_until_a_short_page_or_the_total() {
    let (server, p) = setup().await;
    mock(&server, "GET", &clients_path(), no_items()).await;
    let project = |id: usize| json!({"id": id, "name": format!("P{id}"), "active": true});
    let first: Vec<_> = (1..=100).map(project).collect();
    for (page, items) in [("1", json!(first)), ("2", json!([project(101)]))] {
        Mock::given(method("GET"))
            .and(path(ws("projects")))
            .and(query_param("page", page))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(json!({"data": items, "total": 101})),
            )
            .mount(&server)
            .await;
    }
    let task = |id: usize| json!({"id": id, "name": format!("T{id}"), "project_id": 1});
    // Pages of the size Toggl answers: 1 is full, the second page of 2 is short.
    for (page, ids, per_page) in [("1", vec![1], 1), ("2", vec![2], 2), ("3", vec![3], 2)] {
        Mock::given(method("GET"))
            .and(path(ws("tasks")))
            .and(query_param("page", page))
            .respond_with(ResponseTemplate::new(200).set_body_json(
                json!({"per_page": per_page, "data": ids.into_iter().map(task).collect::<Vec<_>>()}),
            ))
            .mount(&server)
            .await;
    }
    let catalog = p.catalog().await.unwrap();
    assert_eq!(catalog.clients, []);
    assert_eq!(catalog.projects.len(), 101);
    assert_eq!(catalog.activities.len(), 2, "a short page ends paging");
}

#[tokio::test]
async fn refused_catalog_route_names_the_operation() {
    let (server, p) = setup().await;
    mock(&server, "GET", &clients_path(), ResponseTemplate::new(403)).await;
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
async fn invalid_stored_workspace_asks_for_credentials() {
    let server = server_with("workspaces_one.json").await;
    for stored in [WS, "x:y", "9001:"] {
        let p = provider(&server, Some(stored));
        assert!(matches!(p.verify().await, Err(ProviderError::Auth(m)) if m.contains("not valid")));
        assert!(matches!(p.catalog().await, Err(ProviderError::Auth(_))));
    }
}

#[tokio::test]
async fn start_tracks_in_whole_utc_seconds() {
    let (server, p) = setup().await;
    mock(
        &server,
        "POST",
        &ws("tracking/start"),
        respond(200, "entry_running.json"),
    )
    .await;
    let start = at(30, 8, 0) + SignedDuration::from_millis(750);
    let remote = p.start(&entry(start, None), &target(None)).await.unwrap();
    assert_eq!(remote.key, RUNNING);
    assert_eq!(
        bodies(&server, "POST", &ws("tracking/start")).await,
        [json!({
            "type": "activity",
            "project_id": 501,
            "task_id": 601,
            "description": "Homepage",
            "start": "2026-11-30T08:00:00Z",
        })]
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
        &ws("tracking/start"),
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
    let sent = bodies(&server, "POST", &ws("tracking/start")).await;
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
        &ws("tracking/start"),
        ResponseTemplate::new(502),
    )
    .await;
    let e = entry(at(1, 8, 0), None);
    let err = p.start(&e, &target(None)).await.unwrap_err();
    assert_eq!(err.class(), ErrorClass::Retryable);
    assert!(err.outcome_unknown());
    // The engine retries with the lost answer flagged.
    let retry = || SyncTarget {
        outcome_unknown: true,
        ..target(None)
    };
    // The first attempt did start it.
    mock(
        &server,
        "GET",
        &ws("tracking/current"),
        respond(200, "entry_running.json"),
    )
    .await;
    assert_eq!(p.start(&e, &retry()).await.unwrap().key, RUNNING);
    assert_eq!(
        requests(&server, "POST", &ws("tracking/start")).await.len(),
        1
    );

    // Nothing running (204): start it again.
    let other = entry(at(1, 9, 0), None);
    server.reset().await;
    mock(
        &server,
        "GET",
        &ws("tracking/current"),
        ResponseTemplate::new(204),
    )
    .await;
    let mut created = fixture("entry_running.json");
    created["id"] = json!(809);
    mock(
        &server,
        "POST",
        &ws("tracking/start"),
        ResponseTemplate::new(200).set_body_json(created),
    )
    .await;
    assert_eq!(p.start(&other, &retry()).await.unwrap().key, "809");
}

#[tokio::test]
async fn first_attempt_does_not_check_for_a_lost_answer() {
    let (server, p) = setup().await;
    mock(
        &server,
        "POST",
        &ws("tracking/start"),
        respond(200, "entry_running.json"),
    )
    .await;
    p.start(&entry(at(30, 8, 0), None), &target(None))
        .await
        .unwrap();
    assert_eq!(count(&server).await, 1);
}

#[tokio::test]
async fn stop_sets_the_duration_of_this_entry() {
    let (server, p) = setup().await;
    mock(
        &server,
        "PATCH",
        &entry_path(RUNNING),
        ResponseTemplate::new(204),
    )
    .await;
    let remote = p
        .stop(
            &entry(at(30, 8, 0), Some(at(30, 9, 30))),
            &target(Some(RUNNING)),
        )
        .await
        .unwrap();
    assert_eq!(remote.key, RUNNING);
    assert_eq!(
        bodies(&server, "PATCH", &entry_path(RUNNING)).await,
        [json!({"start": "2026-11-30T08:00:00Z", "duration": 5400})]
    );
}

#[tokio::test]
async fn stop_of_an_entry_deleted_in_toggl_creates_it_again() {
    let (server, p) = setup().await;
    mock(
        &server,
        "PATCH",
        &entry_path(RUNNING),
        ResponseTemplate::new(404).set_body_json(json!({"error": "not_found"})),
    )
    .await;
    mock(
        &server,
        "POST",
        &ws(&format!("tasks/{DESIGN}/time-entries")),
        respond(201, "entry_stopped.json"),
    )
    .await;
    let remote = p
        .stop(
            &entry(at(30, 8, 0), Some(at(30, 9, 30))),
            &target(Some(RUNNING)),
        )
        .await
        .unwrap();
    assert_eq!(remote.key, STOPPED);
}

#[tokio::test]
async fn refused_write_is_rejected_with_the_operation() {
    let (server, p) = setup().await;
    mock(
        &server,
        "PATCH",
        &entry_path(RUNNING),
        ResponseTemplate::new(403),
    )
    .await;
    let e = entry(at(30, 8, 0), Some(at(30, 9, 30)));
    let err = p.stop(&e, &target(Some(RUNNING))).await.unwrap_err();
    assert_eq!(err.class(), ErrorClass::NonRetryable);
    assert!(
        err.message().contains("does not permit stopping a timer"),
        "{err}"
    );
}

#[tokio::test]
async fn create_sends_a_completed_entry_to_its_task() {
    let (server, p) = setup().await;
    let task_path = ws(&format!("tasks/{DESIGN}/time-entries"));
    mock(
        &server,
        "POST",
        &task_path,
        respond(201, "entry_stopped.json"),
    )
    .await;
    let remote = p
        .create(&entry(at(30, 8, 0), Some(at(30, 9, 30))), &target(None))
        .await
        .unwrap();
    assert_eq!(remote.key, STOPPED);
    assert_eq!(
        bodies(&server, "POST", &task_path).await,
        [json!({
            "type": "activity",
            "project_id": 501,
            "task_id": 601,
            "description": "Homepage",
            "start": "2026-11-30T08:00:00Z",
            "duration": 5400,
        })]
    );

    // Without a task: the taskless route.
    mock(
        &server,
        "POST",
        &ws("time-entries"),
        respond(201, "entry_stopped.json"),
    )
    .await;
    let taskless = SyncTarget {
        activity_id: None,
        ..target(None)
    };
    p.create(&entry(at(30, 8, 0), Some(at(30, 9, 30))), &taskless)
        .await
        .unwrap();
    let sent = bodies(&server, "POST", &ws("time-entries")).await;
    assert_eq!(sent[0]["task_id"], Value::Null);
}

#[tokio::test]
async fn create_retry_after_a_lost_answer_finds_the_entry() {
    let (server, p) = setup().await;
    let task_path = ws(&format!("tasks/{DESIGN}/time-entries"));
    mock(&server, "POST", &task_path, ResponseTemplate::new(504)).await;
    let e = entry(at(1, 8, 0), Some(at(1, 9, 30)));
    assert!(
        p.create(&e, &target(None))
            .await
            .unwrap_err()
            .outcome_unknown()
    );
    mock(
        &server,
        "GET",
        &ws("time-entries"),
        respond(200, "time_entries.json"),
    )
    .await;
    let retry = SyncTarget {
        outcome_unknown: true,
        ..target(None)
    };
    assert_eq!(p.create(&e, &retry).await.unwrap().key, STOPPED);
    assert_eq!(
        requests(&server, "GET", &ws("time-entries")).await[0].1,
        "date_from=2026-12-01T08%3A00%3A00Z&date_to=2026-12-01T08%3A00%3A01Z&include_taskless=true&per_page=100&page=1"
    );
    assert_eq!(requests(&server, "POST", &task_path).await.len(), 1);
}

#[tokio::test]
async fn update_sends_every_field() {
    let (server, p) = setup().await;
    mock(
        &server,
        "PATCH",
        &entry_path(STOPPED),
        ResponseTemplate::new(204),
    )
    .await;
    let before = entry(at(30, 8, 0), Some(at(30, 9, 30)));
    let mut after = before.clone();
    after.start = at(30, 8, 15);
    after.description = "Homepage (edited)".into();
    let t = SyncTarget {
        activity_id: None,
        ..target(Some(STOPPED))
    };
    assert_eq!(p.update(&before, &after, &t).await.unwrap().key, STOPPED);
    assert_eq!(
        bodies(&server, "PATCH", &entry_path(STOPPED)).await,
        [json!({
            "project_id": 501,
            "task_id": null,
            "description": "Homepage (edited)",
            "start": "2026-11-30T08:15:00Z",
            "duration": 4500,
        })]
    );

    // A running entry stays running: no duration.
    server.reset().await;
    mock(
        &server,
        "PATCH",
        &entry_path(STOPPED),
        ResponseTemplate::new(204),
    )
    .await;
    let running = entry(at(30, 8, 0), None);
    p.update(&running, &running, &t).await.unwrap();
    let sent = bodies(&server, "PATCH", &entry_path(STOPPED)).await;
    assert_eq!(sent[0].get("duration"), None);
}

#[tokio::test]
async fn update_without_remote_or_of_a_deleted_entry_creates_it() {
    let (server, p) = setup().await;
    mock(
        &server,
        "PATCH",
        &entry_path(STOPPED),
        ResponseTemplate::new(404),
    )
    .await;
    let task_path = ws(&format!("tasks/{DESIGN}/time-entries"));
    mock(
        &server,
        "POST",
        &task_path,
        respond(201, "entry_stopped.json"),
    )
    .await;
    let e = entry(at(30, 8, 0), Some(at(30, 9, 30)));
    p.update(&e, &e, &target(Some(STOPPED))).await.unwrap();
    p.update(&e, &e, &target(None)).await.unwrap();
    assert_eq!(requests(&server, "POST", &task_path).await.len(), 2);
}

#[tokio::test]
async fn delete_removes_the_entry_and_tolerates_gone_ones() {
    let (server, p) = setup().await;
    mock(
        &server,
        "DELETE",
        &entry_path(STOPPED),
        ResponseTemplate::new(204),
    )
    .await;
    let e = entry(at(30, 8, 0), Some(at(30, 9, 30)));
    p.delete(&e, &target(Some(STOPPED))).await.unwrap();
    assert_eq!(
        requests(&server, "DELETE", &entry_path(STOPPED))
            .await
            .len(),
        1
    );
    p.delete(&e, &target(None)).await.unwrap();
    assert_eq!(count(&server).await, 1, "nothing to delete without remote");

    server.reset().await;
    mock(
        &server,
        "DELETE",
        &entry_path(STOPPED),
        ResponseTemplate::new(404),
    )
    .await;
    p.delete(&e, &target(Some(STOPPED))).await.unwrap();
}

#[tokio::test]
async fn list_maps_tracked_work_overlapping_the_range() {
    let (server, p) = setup().await;
    mock(
        &server,
        "GET",
        &ws("time-entries"),
        respond(200, "time_entries.json"),
    )
    .await;
    let listed = p.list(range()).await.unwrap();
    let keys: Vec<_> = listed.iter().map(|e| e.remote.key.as_str()).collect();
    assert_eq!(
        keys,
        ["803", "802", "804"],
        "breaks and drafts are left out; 804 overlaps the range's start"
    );
    let taskless = &listed[0];
    assert_eq!(
        (taskless.start, taskless.end),
        (at(1, 12, 0), Some(at(1, 13, 0)))
    );
    assert_eq!(
        (taskless.project_id.as_ref(), taskless.activity_id.as_ref()),
        (None, None)
    );
    let done = &listed[1];
    assert_eq!(done.end, Some(at(1, 9, 30)));
    assert_eq!(
        (done.project_id.as_deref(), done.activity_id.as_deref()),
        (Some(WEBSITE), Some(DESIGN))
    );
    assert_eq!(done.description, "Homepage");
    assert_eq!(listed[2].description, "");
    // Entries starting a day before the range are fetched (overlaps).
    assert_eq!(
        requests(&server, "GET", &ws("time-entries")).await[0].1,
        "date_from=2026-11-30T00%3A00%3A00Z&date_to=2026-12-02T00%3A00%3A00Z&include_taskless=true&per_page=100&page=1"
    );
}

#[tokio::test]
async fn list_shows_a_running_entry_without_end() {
    let (server, p) = setup().await;
    mock(
        &server,
        "GET",
        &ws("time-entries"),
        ResponseTemplate::new(200).set_body_json(
            json!({"page": 1, "per_page": 100, "data": [fixture("entry_running.json")]}),
        ),
    )
    .await;
    let listed = p.list(range()).await.unwrap();
    assert_eq!((listed[0].start, listed[0].end), (at(1, 8, 0), None));
}

#[tokio::test]
async fn list_pages_past_100_entries() {
    let (server, p) = setup().await;
    let base = fixture("entry_stopped.json");
    let item = |id: u64| {
        let mut e = base.clone();
        e["id"] = json!(id);
        e
    };
    let first: Vec<_> = (1..=100).map(item).collect();
    for (page, items) in [("1", json!(first)), ("2", json!([item(101)]))] {
        Mock::given(method("GET"))
            .and(path(ws("time-entries")))
            .and(query_param("page", page))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({"page": 1, "per_page": 100, "data": items})),
            )
            .mount(&server)
            .await;
    }
    assert_eq!(p.list(range()).await.unwrap().len(), 101);
}

#[tokio::test]
async fn list_matches_local_entries_to_the_second() {
    let (server, p) = setup().await;
    mock(
        &server,
        "GET",
        &ws("time-entries"),
        respond(200, "time_entries.json"),
    )
    .await;
    let listed = p.list(range()).await.unwrap();
    let local = entry(
        at(1, 8, 0) + SignedDuration::from_millis(400),
        Some(at(1, 9, 30)),
    );
    assert!(p.matches_local(&local, &target(Some(STOPPED)), &listed[1]));
}

// --- Request budget ---

/// Every request answers an empty page with Toggl's quota headers.
async fn quota_server(remaining: &str, resets_in: &str) -> (MockServer, Toggl, Arc<FakeClock>) {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            no_items()
                .insert_header("X-Toggl-Quota-Remaining", remaining)
                .insert_header("X-Toggl-Quota-Resets-In", resets_in),
        )
        .mount(&server)
        .await;
    let (p, clock) = provider_at(&server, Some(CHOICE));
    (server, p, clock)
}

#[tokio::test]
async fn pulls_stop_before_the_free_quota_and_leave_room_for_pushes() {
    let server = MockServer::start().await;
    mock(&server, "GET", &ws("time-entries"), no_items()).await;
    let (p, clock) = provider_at(&server, Some(CHOICE));
    for _ in 0..25 {
        p.list(range()).await.unwrap();
    }
    let err = p.list(range()).await.unwrap_err();
    assert_eq!(err.class(), ErrorClass::Retryable);
    assert!(err.message().starts_with("Syncing delayed"), "{err}");
    assert_eq!(count(&server).await, 25, "refused without a request");
    assert_eq!(p.client().remaining(), 5);

    // After an hour the window has room again.
    clock.advance(3600);
    p.list(range()).await.unwrap();
}

#[tokio::test]
async fn quota_headers_correct_the_budget() {
    let (server, p, clock) = quota_server("5", "600").await;
    p.list(range()).await.unwrap();
    assert_eq!(p.client().remaining(), 5);
    // Only pushes may use the last five.
    assert!(p.list(range()).await.is_err());
    assert_eq!(count(&server).await, 1);
    clock.advance(600);
    assert_eq!(p.client().remaining(), 29);
    p.list(range()).await.unwrap();
}

#[tokio::test]
async fn paid_plan_quota_raises_the_limit() {
    let (_server, p, _clock) = quota_server("239", "3599").await;
    p.list(range()).await.unwrap();
    assert_eq!(p.client().remaining(), 239);
}

#[tokio::test]
async fn exhausted_quota_delays_syncing_until_reset_and_keeps_changes_queued() {
    let server = MockServer::start().await;
    mock(
        &server,
        "POST",
        &ws("tracking/start"),
        respond(402, "quota_exceeded.json")
            .insert_header("X-Toggl-Quota-Remaining", "0")
            .insert_header("X-Toggl-Quota-Resets-In", "754"),
    )
    .await;
    let (p, clock) = provider_at(&server, Some(CHOICE));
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
        "POST",
        &ws("tracking/start"),
        respond(200, "entry_running.json"),
    )
    .await;
    assert_eq!(p.start(&e, &target(None)).await.unwrap().key, RUNNING);
}

#[tokio::test]
async fn requests_that_never_reach_toggl_do_not_use_the_budget() {
    // Port 1 (tcpmux) is closed on test machines: the connection is refused.
    let p = Toggl::with_base("http://127.0.0.1:1/api/", &creds(Some(CHOICE)), clock());
    for _ in 0..40 {
        assert!(p.ping().await.unwrap_err().is_network());
    }
    assert_eq!(p.client().remaining(), 30);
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
        &ws("time-entries"),
        ResponseTemplate::new(429),
    )
    .await;
    let (p, clock) = provider_at(&server, Some(CHOICE));
    let err = p.list(range()).await.unwrap_err();
    assert_eq!(err.class(), ErrorClass::Retryable);
    assert!(p.list(range()).await.is_err());
    assert_eq!(count(&server).await, 1);
    clock.advance(120);
    assert!(p.list(range()).await.is_err());
    assert_eq!(count(&server).await, 2, "tries again after two minutes");
}
