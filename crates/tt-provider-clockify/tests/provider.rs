//! The Clockify provider against wiremock fixtures (`tests/fixtures/`, live
//! shape, sanitised).

use std::time::Duration;

use jiff::Timestamp;
use serde_json::{Value, json};
use tt_core::model::{
    AccountId, EntryKind, ORGANIZATION_KEY, RemoteRef, Rgb, SyncMode, SyncTarget, TimeEntry,
};
use tt_core::provider::{DateRange, Provider, ProviderError, RequiredField};
use tt_provider_clockify::client::{INVALID_KEY, RATE_LIMITED};
use tt_provider_clockify::provider::{BILLABLE, TAGS, credentials};
use tt_provider_clockify::wire::{User, WireClient, WireEntry, WireProject, WireTask, Workspace};
use tt_provider_clockify::{Clockify, Hosts};
use wiremock::matchers::{body_partial_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const WS: &str = "64a687e29ae1f428e7ebe303";
const USER: &str = "5a0ab5acb07987125438b60f";
const WEBSITE: &str = "5b641568b07987035750505e";
const DESIGN: &str = "57a687e29ae1f428e7ebe107";
const ENTRY: &str = "6a0ab5acb07987125438c001";

fn fixture(name: &str) -> Value {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn respond(status: u16, name: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_json(fixture(name))
}

/// A path under the global region's API base.
fn api(rest: &str) -> String {
    format!("/api/v1/{rest}")
}

fn workspace_path() -> String {
    api(&format!("workspaces/{WS}"))
}

fn ws(rest: &str) -> String {
    api(&format!("workspaces/{WS}/{rest}"))
}

fn user_entries() -> String {
    ws(&format!("user/{USER}/time-entries"))
}

fn entry_path() -> String {
    ws(&format!("time-entries/{ENTRY}"))
}

async fn mock(server: &MockServer, m: &str, p: &str, resp: ResponseTemplate) {
    Mock::given(method(m))
        .and(path(p))
        .respond_with(resp)
        .mount(server)
        .await;
}

/// A provider for `server` with `workspace` (`region:id`) chosen.
fn provider(server: &MockServer, workspace: Option<&str>) -> Clockify {
    let mut creds = credentials("key");
    if let Some(w) = workspace {
        creds.insert(ORGANIZATION_KEY.into(), w.into());
    }
    Clockify::new(Hosts::local(&server.uri()), &creds).with_retry_unit(Duration::from_millis(1))
}

/// A server knowing user "key" in the global region, Acme chosen.
async fn setup() -> (MockServer, Clockify) {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(api("user")))
        .and(header("x-api-key", "key"))
        .respond_with(respond(200, "user.json"))
        .mount(&server)
        .await;
    let p = provider(&server, Some(&format!("global:{WS}")));
    (server, p)
}

fn at(d: u32, h: u32, m: u32) -> Timestamp {
    format!("2026-11-{d:02}T{h:02}:{m:02}:00Z").parse().unwrap()
}

fn target(remote: Option<RemoteRef>) -> SyncTarget {
    SyncTarget {
        remote,
        project_id: Some(WEBSITE.into()),
        activity_id: Some(DESIGN.into()),
        ..SyncTarget::new(AccountId::new(), SyncMode::Timer)
    }
}

fn entry(start: Timestamp, end: Option<Timestamp>) -> TimeEntry {
    let mut e = TimeEntry::started(start);
    e.end = end;
    e.description = "Design review".into();
    e
}

async fn bodies(server: &MockServer, m: &str, p: &str) -> Vec<Value> {
    server
        .received_requests()
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|r: &Request| r.method.as_str() == m && r.url.path() == p)
        .map(|r| serde_json::from_slice(&r.body).unwrap_or(Value::Null))
        .collect()
}

#[test]
fn fixtures_deserialize() {
    let parse = |name: &str| fixture(name);
    serde_json::from_value::<User>(parse("user.json")).unwrap();
    assert_eq!(
        serde_json::from_value::<Vec<Workspace>>(parse("workspaces.json"))
            .unwrap()
            .len(),
        2
    );
    let w: Workspace = serde_json::from_value(parse("workspace.json")).unwrap();
    assert!(w.workspace_settings.unwrap().force_projects);
    serde_json::from_value::<Vec<WireClient>>(parse("clients.json")).unwrap();
    let projects: Vec<WireProject> = serde_json::from_value(parse("projects.json")).unwrap();
    assert_eq!(projects[0].tasks.as_ref().unwrap().len(), 2);
    let plain: Vec<WireProject> = serde_json::from_value(parse("projects_plain.json")).unwrap();
    assert!(plain[0].tasks.is_none());
    serde_json::from_value::<Vec<WireTask>>(parse("tasks.json")).unwrap();
    let running: WireEntry = serde_json::from_value(parse("entry_running.json")).unwrap();
    assert!(running.time_interval.end.is_none());
    serde_json::from_value::<WireEntry>(parse("entry_stopped.json")).unwrap();
    assert_eq!(
        serde_json::from_value::<Vec<WireEntry>>(parse("entries.json"))
            .unwrap()
            .len(),
        5
    );
}

// --- verify, ping, workspaces ---

#[tokio::test]
async fn verify_offers_workspaces_of_the_global_region() {
    let server = MockServer::start().await;
    mock(&server, "GET", &api("user"), respond(200, "user.json")).await;
    mock(
        &server,
        "GET",
        &api("workspaces"),
        respond(200, "workspaces.json"),
    )
    .await;
    let identity = provider(&server, None).verify().await.unwrap();
    assert_eq!(identity.person, "Ada Lovelace");
    let choices: Vec<(&str, &str)> = identity
        .organizations
        .iter()
        .map(|o| (o.id.as_str(), o.name.as_str()))
        .collect();
    assert_eq!(
        choices,
        [
            ("global:64a687e29ae1f428e7ebe303", "Acme"),
            ("global:64a687e29ae1f428e7ebe404", "Side Project")
        ]
    );
}

#[tokio::test]
async fn verify_finds_a_regional_key() {
    let server = MockServer::start().await;
    mock(
        &server,
        "GET",
        &api("user"),
        respond(401, "error_unauthorized.json"),
    )
    .await;
    mock(
        &server,
        "GET",
        "/euc1/api/v1/user",
        respond(200, "user.json"),
    )
    .await;
    mock(
        &server,
        "GET",
        "/euc1/api/v1/workspaces",
        respond(200, "workspaces.json"),
    )
    .await;
    let identity = provider(&server, None).verify().await.unwrap();
    assert_eq!(identity.organizations[0].id, format!("euc1:{WS}"));
    assert_eq!(identity.organizations[0].name, "Acme · EU (Germany)");

    // The chosen regional workspace is used from then on.
    mock(
        &server,
        "GET",
        &format!("/euc1/api/v1/workspaces/{WS}"),
        respond(200, "workspace.json"),
    )
    .await;
    let p = provider(&server, Some(&identity.organizations[0].id));
    assert_eq!(p.verify().await.unwrap().organization, "Acme");
    p.ping().await.unwrap();
}

#[tokio::test]
async fn invalid_key_is_rejected_in_every_region() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(respond(401, "error_unauthorized.json"))
        .expect(5)
        .mount(&server)
        .await;
    let e = provider(&server, None).verify().await.unwrap_err();
    assert_eq!(e, ProviderError::Auth(INVALID_KEY.into()));
}

#[tokio::test]
async fn verify_connect_error_is_network() {
    let p = Clockify::new(Hosts::local("http://127.0.0.1:9"), &credentials("key"));
    assert!(p.verify().await.unwrap_err().is_network());
}

#[tokio::test]
async fn verify_with_workspace_reads_its_rules() {
    let (server, p) = setup().await;
    mock(
        &server,
        "GET",
        &workspace_path(),
        respond(200, "workspace.json"),
    )
    .await;
    assert_eq!(p.capabilities().required_fields, []);
    let identity = p.verify().await.unwrap();
    assert_eq!(
        (identity.person.as_str(), identity.organization.as_str()),
        ("Ada Lovelace", "Acme")
    );
    assert_eq!(identity.organizations, []);
    assert_eq!(p.capabilities().required_fields, [RequiredField::Project]);
}

#[tokio::test]
async fn lost_workspace_access_needs_attention() {
    let (server, p) = setup().await;
    mock(
        &server,
        "GET",
        &workspace_path(),
        ResponseTemplate::new(403).set_body_json(json!({"message": "Access Denied", "code": 403})),
    )
    .await;
    assert!(matches!(p.verify().await, Err(ProviderError::Auth(_))));
}

// --- catalog ---

async fn workspace_and_clients(server: &MockServer) {
    mock(
        server,
        "GET",
        &workspace_path(),
        respond(200, "workspace.json"),
    )
    .await;
    mock(server, "GET", &ws("clients"), respond(200, "clients.json")).await;
}

#[tokio::test]
async fn catalog_maps_tasks_to_project_activities() {
    let (server, p) = setup().await;
    workspace_and_clients(&server).await;
    Mock::given(method("GET"))
        .and(path(ws("projects")))
        .and(query_param("hydrated", "true"))
        .respond_with(respond(200, "projects.json"))
        .mount(&server)
        .await;
    let c = p.catalog().await.unwrap();
    assert_eq!(c.clients.len(), 2);
    assert!(c.clients[1].archived);
    let website = c.project(WEBSITE).unwrap();
    assert_eq!(
        website.client_id.as_deref(),
        Some("44a687e29ae1f428e7ebe305")
    );
    assert_eq!(c.project_by_name("Internal").unwrap().client_id, None);
    assert_eq!(website.color, Rgb::parse("#8BC34A"));
    assert!(
        c.clients.iter().all(|c| c.color.is_none()),
        "no client colors"
    );
    let acts: Vec<(&str, Option<&str>, bool)> = c
        .activities
        .iter()
        .map(|a| (a.name.as_str(), a.project_id.as_deref(), a.archived))
        .collect();
    assert_eq!(
        acts,
        [
            ("Design", Some(WEBSITE), false),
            ("Launch", Some(WEBSITE), true),
            ("Maintenance", Some("5b641568b079870357505060"), true),
        ]
    );
    let active = c.active();
    assert_eq!(active.activities.len(), 1);
    assert_eq!(active.projects.len(), 2);
    assert_eq!(p.capabilities().required_fields, [RequiredField::Project]);
    assert!(
        !server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .any(|r| r.url.path().ends_with("/tasks")),
        "hydrated projects need no task requests"
    );
}

#[tokio::test]
async fn hydrated_tasks_without_project_id_belong_to_their_project() {
    let (server, p) = setup().await;
    workspace_and_clients(&server).await;
    let mut projects = fixture("projects.json");
    for p in projects.as_array_mut().unwrap() {
        for t in p["tasks"].as_array_mut().into_iter().flatten() {
            t.as_object_mut().unwrap().remove("projectId");
        }
    }
    // Unreadable and missing colors: no color, the catalog still loads.
    projects[0]["color"] = "green".into();
    projects[1].as_object_mut().unwrap().remove("color");
    mock(
        &server,
        "GET",
        &ws("projects"),
        ResponseTemplate::new(200).set_body_json(projects),
    )
    .await;
    let c = p.catalog().await.unwrap();
    let design = c.activities.iter().find(|a| a.id == DESIGN).unwrap();
    assert_eq!(design.project_id.as_deref(), Some(WEBSITE));
    assert_eq!(c.project(WEBSITE).unwrap().color, None);
    assert_eq!(c.project_by_name("Internal").unwrap().color, None);
}

#[tokio::test]
async fn catalog_fetches_tasks_per_active_project_without_hydration() {
    let (server, p) = setup().await;
    workspace_and_clients(&server).await;
    mock(
        &server,
        "GET",
        &ws("projects"),
        respond(200, "projects_plain.json"),
    )
    .await;
    Mock::given(method("GET"))
        .and(path(ws(&format!("projects/{WEBSITE}/tasks"))))
        .and(query_param("is-active", "true"))
        .respond_with(respond(200, "tasks.json"))
        .expect(1)
        .mount(&server)
        .await;
    mock(
        &server,
        "GET",
        &ws("projects/5b641568b07987035750505f/tasks"),
        ResponseTemplate::new(200).set_body_json(json!([])),
    )
    .await;
    let c = p.catalog().await.unwrap();
    assert_eq!(c.activities.len(), 1);
    assert_eq!(c.activities[0].project_id.as_deref(), Some(WEBSITE));
    let task_calls = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|r| r.url.path().ends_with("/tasks"))
        .count();
    assert_eq!(task_calls, 2, "archived projects are skipped");
}

#[tokio::test]
async fn catalog_reads_a_second_page() {
    let (server, p) = setup().await;
    let p = p.with_page_size(1);
    mock(
        &server,
        "GET",
        &workspace_path(),
        respond(200, "workspace.json"),
    )
    .await;
    let clients = fixture("clients.json");
    for (page, last) in [("1", "false"), ("2", "true")] {
        let i: usize = page.parse::<usize>().unwrap() - 1;
        Mock::given(method("GET"))
            .and(path(ws("clients")))
            .and(query_param("page", page))
            .and(query_param("page-size", "1"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("Last-Page", last)
                    .set_body_json(json!([clients[i].clone()])),
            )
            .mount(&server)
            .await;
    }
    mock(
        &server,
        "GET",
        &ws("projects"),
        ResponseTemplate::new(200).set_body_json(json!([])),
    )
    .await;
    let c = p.catalog().await.unwrap();
    assert_eq!(c.clients.len(), 2);
}

// --- writes ---

#[tokio::test]
async fn backdated_start_posts_without_end() {
    let (server, p) = setup().await;
    mock(
        &server,
        "POST",
        &ws("time-entries"),
        respond(201, "entry_running.json"),
    )
    .await;
    let remote = p
        .start(&entry(at(30, 8, 0), None), &target(None))
        .await
        .unwrap();
    assert_eq!(remote, RemoteRef::new(ENTRY));
    assert_eq!(
        bodies(&server, "POST", &ws("time-entries")).await,
        [json!({
            "start": "2026-11-30T08:00:00Z",
            "projectId": WEBSITE,
            "taskId": DESIGN,
            "description": "Design review"
        })]
    );
}

#[tokio::test]
async fn stop_sets_the_end_of_this_entry() {
    let (server, p) = setup().await;
    mock(
        &server,
        "PUT",
        &entry_path(),
        respond(200, "entry_stopped.json"),
    )
    .await;
    let remote = RemoteRef::new(ENTRY);
    let got = p
        .stop(
            &entry(at(30, 8, 0), Some(at(30, 9, 30))),
            &target(Some(remote.clone())),
        )
        .await
        .unwrap();
    assert_eq!(got, remote);
    assert_eq!(
        bodies(&server, "PUT", &entry_path()).await,
        [json!({
            "start": "2026-11-30T08:00:00Z",
            "end": "2026-11-30T09:30:00Z",
            "projectId": WEBSITE,
            "taskId": DESIGN,
            "description": "Design review"
        })]
    );
    assert!(
        bodies(&server, "PATCH", &user_entries()).await.is_empty(),
        "the user-level stop is never used"
    );
}

#[tokio::test]
async fn stop_of_an_entry_deleted_in_clockify_creates_it_again() {
    let (server, p) = setup().await;
    mock(
        &server,
        "PUT",
        &entry_path(),
        // What Clockify answers for a deleted entry.
        respond(400, "error_entry_gone.json"),
    )
    .await;
    Mock::given(method("POST"))
        .and(path(ws("time-entries")))
        .and(body_partial_json(json!({"end": "2026-11-30T09:30:00Z"})))
        .respond_with(
            ResponseTemplate::new(201)
                .set_body_json(json!({"id": "new", "timeInterval": {"start": "2026-11-30T08:00:00Z", "end": "2026-11-30T09:30:00Z"}})),
        )
        .expect(1)
        .mount(&server)
        .await;
    mock(
        &server,
        "GET",
        &workspace_path(),
        respond(200, "workspace.json"),
    )
    .await;
    let got = p
        .stop(
            &entry(at(30, 8, 0), Some(at(30, 9, 30))),
            &target(Some(RemoteRef::new(ENTRY))),
        )
        .await
        .unwrap();
    assert_eq!(got, RemoteRef::new("new"));
}

#[tokio::test]
async fn writes_in_a_lost_workspace_need_attention() {
    let (server, p) = setup().await;
    let gone =
        ResponseTemplate::new(404).set_body_json(json!({"message": "not found", "code": 404}));
    mock(&server, "PUT", &entry_path(), gone.clone()).await;
    mock(&server, "GET", &workspace_path(), gone).await;
    mock(
        &server,
        "POST",
        &ws("time-entries"),
        ResponseTemplate::new(403).set_body_json(json!({"message": "forbidden", "code": 403})),
    )
    .await;
    let e = entry(at(30, 8, 0), Some(at(30, 9, 30)));
    let err = p
        .stop(&e, &target(Some(RemoteRef::new(ENTRY))))
        .await
        .unwrap_err();
    assert!(matches!(err, ProviderError::Auth(_)), "{err:?}");
    assert_eq!(posts(&server).await, 0, "not created again");
    let err = p.create(&e, &target(None)).await.unwrap_err();
    assert!(matches!(err, ProviderError::Auth(_)), "{err:?}");
}

#[tokio::test]
async fn update_sends_every_field_and_keeps_billable_and_tags() {
    let (server, p) = setup().await;
    mock(
        &server,
        "PUT",
        &entry_path(),
        respond(200, "entry_stopped.json"),
    )
    .await;
    let remote = RemoteRef::new(ENTRY)
        .with(BILLABLE, "true")
        .with(TAGS, "63a687e29ae1f428e7ebe201");
    let before = entry(at(30, 8, 0), Some(at(30, 10, 30)));
    let after = entry(at(30, 8, 0), Some(at(30, 11, 0)));
    p.update(&before, &after, &target(Some(remote)))
        .await
        .unwrap();
    let sent = bodies(&server, "PUT", &entry_path()).await;
    assert_eq!(sent[0]["end"], "2026-11-30T11:00:00Z");
    assert_eq!(sent[0]["start"], "2026-11-30T08:00:00Z");
    assert_eq!(sent[0]["billable"], true);
    assert_eq!(sent[0]["tagIds"], json!(["63a687e29ae1f428e7ebe201"]));
}

#[tokio::test]
async fn create_posts_a_completed_entry_and_delete_tolerates_gone() {
    let (server, p) = setup().await;
    mock(
        &server,
        "POST",
        &ws("time-entries"),
        respond(201, "entry_stopped.json"),
    )
    .await;
    let e = entry(at(30, 8, 0), Some(at(30, 9, 30)));
    let remote = p.create(&e, &target(None)).await.unwrap();
    assert_eq!(
        bodies(&server, "POST", &ws("time-entries")).await[0]["end"],
        "2026-11-30T09:30:00Z"
    );
    Mock::given(method("DELETE"))
        .and(path(entry_path()))
        .respond_with(ResponseTemplate::new(204))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    mock(
        &server,
        "DELETE",
        &entry_path(),
        respond(400, "error_entry_gone.json"),
    )
    .await;
    mock(
        &server,
        "GET",
        &workspace_path(),
        respond(200, "workspace.json"),
    )
    .await;
    let t = target(Some(remote));
    p.delete(&e, &t).await.unwrap();
    p.delete(&e, &t).await.unwrap();
    p.delete(&e, &target(None)).await.unwrap();
}

#[tokio::test]
async fn delete_in_a_lost_workspace_is_an_error() {
    let (server, p) = setup().await;
    let gone =
        ResponseTemplate::new(404).set_body_json(json!({"message": "not found", "code": 404}));
    mock(&server, "DELETE", &entry_path(), gone.clone()).await;
    mock(&server, "GET", &workspace_path(), gone).await;
    let e = entry(at(30, 8, 0), Some(at(30, 9, 30)));
    let err = p
        .delete(&e, &target(Some(RemoteRef::new(ENTRY))))
        .await
        .unwrap_err();
    assert!(matches!(err, ProviderError::Auth(_)), "{err:?}");
}

#[tokio::test]
async fn new_entries_on_billable_projects_are_billable() {
    let (server, p) = setup().await;
    workspace_and_clients(&server).await;
    mock(
        &server,
        "GET",
        &ws("projects"),
        respond(200, "projects.json"),
    )
    .await;
    mock(
        &server,
        "POST",
        &ws("time-entries"),
        respond(201, "entry_running.json"),
    )
    .await;
    p.catalog().await.unwrap();
    p.start(&entry(at(30, 8, 0), None), &target(None))
        .await
        .unwrap();
    let mut internal = target(None);
    internal.project_id = Some("5b641568b07987035750505f".into());
    internal.activity_id = None;
    p.start(&entry(at(30, 8, 0), None), &internal)
        .await
        .unwrap();
    let sent = bodies(&server, "POST", &ws("time-entries")).await;
    assert_eq!(sent[0]["billable"], true, "Website is billable");
    assert_eq!(sent[1].get("billable"), None, "Internal is not");
}

#[tokio::test]
async fn created_entries_keep_clockifys_billable_default_and_tags() {
    let (server, p) = setup().await;
    let mut created = fixture("entry_running.json");
    created["billable"] = json!(true);
    created["tagIds"] = json!(["t1", "t2"]);
    mock(
        &server,
        "POST",
        &ws("time-entries"),
        ResponseTemplate::new(201).set_body_json(created),
    )
    .await;
    let remote = p
        .start(&entry(at(30, 8, 0), None), &target(None))
        .await
        .unwrap();
    assert_eq!(
        remote,
        RemoteRef::new(ENTRY)
            .with(BILLABLE, "true")
            .with(TAGS, "t1,t2")
    );
    // The stop sends them back.
    mock(
        &server,
        "PUT",
        &entry_path(),
        respond(200, "entry_stopped.json"),
    )
    .await;
    p.stop(
        &entry(at(30, 8, 0), Some(at(30, 9, 30))),
        &target(Some(remote)),
    )
    .await
    .unwrap();
    let sent = bodies(&server, "PUT", &entry_path()).await;
    assert_eq!(sent[0]["billable"], true);
    assert_eq!(sent[0]["tagIds"], json!(["t1", "t2"]));
}

#[tokio::test]
async fn retried_create_looks_up_the_whole_entry_span() {
    let (server, p) = setup().await;
    lost_first_post(&server, respond(201, "entry_stopped.json")).await;
    Mock::given(method("GET"))
        .and(path(user_entries()))
        .and(query_param("start", "2026-11-30T08:00:00Z"))
        .and(query_param("end", "2026-11-30T09:30:01Z"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!([fixture("entry_stopped.json")])),
        )
        .expect(1)
        .mount(&server)
        .await;
    let mut t = target(None);
    let e = entry(at(30, 8, 0), Some(at(30, 9, 30)));
    assert!(p.create(&e, &t).await.unwrap_err().outcome_unknown());
    // The engine marks the retry, also after a restart (a new provider).
    t.outcome_unknown = true;
    let restarted = provider(&server, Some(&format!("global:{WS}")));
    assert_eq!(
        restarted.create(&e, &t).await.unwrap(),
        RemoteRef::new(ENTRY)
    );
    assert_eq!(posts(&server).await, 1);
}

/// A POST whose first answer is lost (a 503 stands in for the timeout),
/// then `then`.
async fn lost_first_post(server: &MockServer, then: ResponseTemplate) {
    Mock::given(method("POST"))
        .and(path(ws("time-entries")))
        .respond_with(ResponseTemplate::new(503))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(server)
        .await;
    mock(server, "POST", &ws("time-entries"), then).await;
}

async fn posts(server: &MockServer) -> usize {
    bodies(server, "POST", &ws("time-entries")).await.len()
}

#[tokio::test]
async fn retried_start_adopts_the_timer_of_the_lost_attempt() {
    let (server, p) = setup().await;
    lost_first_post(&server, respond(201, "entry_running.json")).await;
    let mut running = fixture("entry_running.json");
    running["billable"] = json!(true);
    running["tagIds"] = json!(["t1"]);
    Mock::given(method("GET"))
        .and(path(user_entries()))
        .and(query_param("in-progress", "true"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([running])))
        .mount(&server)
        .await;
    let mut t = target(None);
    let e = entry(at(30, 8, 0), None);
    assert!(p.start(&e, &t).await.is_err());
    t.outcome_unknown = true;
    assert_eq!(
        p.start(&e, &t).await.unwrap(),
        RemoteRef::new(ENTRY)
            .with(BILLABLE, "true")
            .with(TAGS, "t1"),
        "adopted with what a later update must keep"
    );
    assert_eq!(posts(&server).await, 1, "the retry found the entry");
}

#[tokio::test]
async fn retried_create_posts_when_nothing_matches() {
    let (server, p) = setup().await;
    lost_first_post(&server, respond(201, "entry_stopped.json")).await;
    mock(
        &server,
        "GET",
        &user_entries(),
        ResponseTemplate::new(200).set_body_json(json!([])),
    )
    .await;
    let mut t = target(None);
    let e = entry(at(30, 8, 0), Some(at(30, 9, 30)));
    assert!(p.create(&e, &t).await.is_err());
    t.outcome_unknown = true;
    p.create(&e, &t).await.unwrap();
    assert_eq!(posts(&server).await, 2);
    // Without the flag there is nothing to check (no lookup).
    t.outcome_unknown = false;
    p.create(&e, &t).await.unwrap();
    let lookups = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|r| r.method.as_str() == "GET" && r.url.path() == user_entries())
        .count();
    assert_eq!(lookups, 1);
}

#[tokio::test]
async fn workspace_rule_errors_keep_clockifys_message() {
    let (server, p) = setup().await;
    mock(
        &server,
        "PUT",
        &entry_path(),
        respond(400, "error_project_required.json"),
    )
    .await;
    let mut t = target(Some(RemoteRef::new(ENTRY)));
    t.project_id = None;
    let e = p
        .stop(&entry(at(30, 8, 0), Some(at(30, 9, 0))), &t)
        .await
        .unwrap_err();
    assert_eq!(
        e,
        ProviderError::Rejected {
            status: 400,
            message: "Project is required for time entries in this workspace".into()
        }
    );
    assert_eq!(e.class(), tt_core::provider::ErrorClass::NonRetryable);
}

#[tokio::test]
async fn rate_limited_create_is_retried_then_succeeds() {
    let (server, p) = setup().await;
    Mock::given(method("POST"))
        .and(path(ws("time-entries")))
        .respond_with(ResponseTemplate::new(429))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    mock(
        &server,
        "POST",
        &ws("time-entries"),
        respond(201, "entry_stopped.json"),
    )
    .await;
    let remote = p
        .create(&entry(at(30, 8, 0), Some(at(30, 9, 30))), &target(None))
        .await
        .unwrap();
    assert_eq!(remote, RemoteRef::new(ENTRY));
}

#[tokio::test]
async fn persistent_rate_limit_delays_sync() {
    let (server, p) = setup().await;
    mock(
        &server,
        "POST",
        &ws("time-entries"),
        ResponseTemplate::new(429),
    )
    .await;
    let e = p
        .create(&entry(at(30, 8, 0), Some(at(30, 9, 30))), &target(None))
        .await
        .unwrap_err();
    assert_eq!(e.message(), RATE_LIMITED);
    assert!(matches!(e, ProviderError::RateLimited { .. }), "{e:?}");
    assert!(!e.outcome_unknown(), "a 429 means nothing was created");
}

// --- list ---

#[tokio::test]
async fn list_maps_entries_and_skips_time_off() {
    let (server, p) = setup().await;
    mock(
        &server,
        "GET",
        &user_entries(),
        respond(200, "entries.json"),
    )
    .await;
    let range = DateRange::new(at(30, 0, 0), at(30, 23, 0));
    let listed = p.list(range).await.unwrap();
    let keys: Vec<&str> = listed.iter().map(|e| e.remote.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "6a0ab5acb07987125438c003",
            "6a0ab5acb07987125438c002",
            ENTRY
        ],
        "time off and entries outside the range are left out"
    );
    let running = &listed[0];
    assert_eq!(running.end, None);
    assert_eq!(running.project_id.as_deref(), Some(WEBSITE));
    assert_eq!(running.description, "Web app timer");
    assert_eq!(listed[1].kind, EntryKind::Break { break_type: None });
    let done = &listed[2];
    assert_eq!(done.remote.get(BILLABLE), Some("true"));
    assert_eq!(done.remote.get(TAGS), Some("63a687e29ae1f428e7ebe201"));
    assert_eq!(done.activity_id.as_deref(), Some(DESIGN));
    // The running entry comes with the list: no extra request for it.
    let reqs = server.received_requests().await.unwrap();
    assert_eq!(reqs.len(), 2, "the user and one page");
    let q = reqs
        .iter()
        .find(|r| r.url.path() == user_entries())
        .unwrap()
        .url
        .query()
        .unwrap()
        .to_owned();
    assert!(
        q.contains("start=2026-11-29T00%3A00%3A00Z") && q.contains("end=2026-11-30T23%3A00%3A00Z"),
        "{q}"
    );
}

#[tokio::test]
async fn list_reads_450_entries_over_pages() {
    let (server, p) = setup().await;
    let p = p.with_page_size(200);
    let template = fixture("entry_stopped.json");
    let all: Vec<Value> = (0..450)
        .map(|i| {
            let mut e = template.clone();
            let start = at(30, 0, 0) + jiff::SignedDuration::from_mins(i);
            e["id"] = json!(format!("e{i:03}"));
            e["timeInterval"]["start"] = json!(start.to_string());
            e["timeInterval"]["end"] =
                json!((start + jiff::SignedDuration::from_secs(30)).to_string());
            e
        })
        .collect();
    for (page, chunk) in all.chunks(200).enumerate() {
        let n = (page + 1).to_string();
        Mock::given(method("GET"))
            .and(path(user_entries()))
            .and(query_param("page", n.as_str()))
            .and(query_param("page-size", "200"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("Last-Page", if page == 2 { "true" } else { "false" })
                    .set_body_json(chunk.to_vec()),
            )
            .expect(1)
            .mount(&server)
            .await;
    }
    let listed = p
        .list(DateRange::new(at(30, 0, 0), at(30, 23, 0)))
        .await
        .unwrap();
    assert_eq!(listed.len(), 450);
}

#[tokio::test]
async fn locked_entries_are_foreign_changes() {
    let (server, p) = setup().await;
    mock(
        &server,
        "GET",
        &user_entries(),
        respond(200, "entries.json"),
    )
    .await;
    let listed = p
        .list(DateRange::new(at(20, 0, 0), at(21, 0, 0)))
        .await
        .unwrap();
    let locked: Vec<bool> = listed.iter().map(|e| p.is_foreign_change(e)).collect();
    assert_eq!(locked, [true]);
}

#[tokio::test]
async fn matches_local_compares_seconds_and_fields() {
    let (server, p) = setup().await;
    mock(
        &server,
        "GET",
        &user_entries(),
        respond(200, "entries.json"),
    )
    .await;
    let listed = p
        .list(DateRange::new(at(30, 0, 0), at(30, 23, 0)))
        .await
        .unwrap();
    let done = listed.iter().find(|e| e.remote.key == ENTRY).unwrap();
    let local = entry(at(30, 8, 0), Some(at(30, 9, 30)));
    assert!(p.matches_local(&local, &target(None), done));
    let mut changed = local.clone();
    changed.end = Some(at(30, 10, 0));
    assert!(!p.matches_local(&changed, &target(None), done));
}

#[test]
fn setup_info_and_capabilities() {
    let p = Clockify::new(Hosts::clockify(), &credentials(""));
    let info = p.setup_info();
    assert_eq!(info.display_name, "Clockify");
    assert_eq!(info.fields.len(), 1);
    assert!(info.fields[0].secret);
    let c = p.capabilities();
    assert_eq!(c.sync_modes, [SyncMode::Timer], "no sync-mode picker");
    assert!(c.backdated_start && c.running_timer && c.edit && c.delete);
    assert!(!c.reopen);
    assert_eq!(c.max_description_len, Some(3000));
}
