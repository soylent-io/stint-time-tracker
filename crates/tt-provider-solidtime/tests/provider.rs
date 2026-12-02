//! The solidtime provider against wiremock fixtures recorded from a local
//! solidtime v0.23.0 (`tests/fixtures/`, `dev/solidtime/record-fixtures.sh`).

use jiff::Timestamp;
use serde_json::{Value, json};
use tt_core::model::{
    AccountId, EntryKind, ORGANIZATION_KEY, RemoteRef, Rgb, SyncMode, SyncTarget, TimeEntry,
};
use tt_core::provider::{DateRange, Provider, ProviderError};
use tt_provider_solidtime::Solidtime;
use tt_provider_solidtime::provider::{credential_warnings, credentials};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const ORG: &str = "c21d95b5-b58d-47e7-a8e7-0851378e9a21";
const SIDE_ORG: &str = "8686dbac-54dd-43a3-951e-cde1934b6a4d";
const MEMBER: &str = "e7e3f9bf-20d9-471f-b8a9-d19efc071aac";
const WEBSITE: &str = "81fd7d63-d665-4303-9d21-2ff68ca33aaf";
const DESIGN: &str = "8903a73f-99c1-4c74-9beb-6537941c4134";
const ENTRY: &str = "a701e231-736d-4e4d-936a-bad13617b131";
const ACTIVE: &str = "/api/v1/users/me/time-entries/active";

fn fixture(name: &str) -> Value {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn respond(status: u16, name: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_json(fixture(name))
}

fn org(rest: &str) -> String {
    format!("/api/v1/organizations/{ORG}/{rest}")
}

async fn mock(server: &MockServer, m: &str, p: &str, resp: ResponseTemplate) {
    Mock::given(method(m))
        .and(path(p))
        .respond_with(resp)
        .mount(server)
        .await;
}

/// A server answering only token "token", with `memberships`.
async fn server_with(memberships: &str) -> MockServer {
    let server = MockServer::start().await;
    for (p, file) in [
        ("/api/v1/users/me", "me.json"),
        ("/api/v1/users/me/memberships", memberships),
    ] {
        Mock::given(method("GET"))
            .and(path(p))
            .and(header("authorization", "Bearer token"))
            .respond_with(respond(200, file))
            .mount(&server)
            .await;
    }
    server
}

/// A provider for `server` with `organization` chosen at setup.
fn provider(server: &MockServer, organization: Option<&str>) -> Solidtime {
    let mut creds = credentials(&server.uri(), "token");
    if let Some(org) = organization {
        creds.insert(ORGANIZATION_KEY.into(), org.into());
    }
    Solidtime::new(&creds)
}

/// The employee's single membership, Acme chosen.
async fn setup() -> (MockServer, Solidtime) {
    let server = server_with("memberships_one.json").await;
    let p = provider(&server, Some(ORG));
    (server, p)
}

fn entry_path() -> String {
    org(&format!("time-entries/{ENTRY}"))
}

fn no_entries() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({"data": [], "meta": {"total": 0}}))
}

fn at(d: u32, h: u32, m: u32) -> Timestamp {
    format!("2026-11-{d:02}T{h:02}:{m:02}:00Z").parse().unwrap()
}

fn target(remote: Option<&str>) -> SyncTarget {
    SyncTarget {
        remote: remote.map(RemoteRef::new),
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

/// `GET …/projects/{id}` answering with `is_billable`.
async fn project_billable(server: &MockServer, id: &str, billable: bool) {
    mock(
        server,
        "GET",
        &org(&format!("projects/{id}")),
        ResponseTemplate::new(200).set_body_json(
            json!({"data": {"id": id, "name": "P", "client_id": null, "is_archived": false, "is_billable": billable}}),
        ),
    )
    .await;
}

#[tokio::test]
async fn verify_one_organization_offers_it_with_the_role_warning() {
    let server = server_with("memberships_one.json").await;
    let identity = provider(&server, None).verify().await.unwrap();
    assert_eq!(identity.person, "Olivia Owner");
    assert_eq!(identity.organizations.len(), 1);
    let acme = &identity.organizations[0];
    assert_eq!((acme.id.as_str(), acme.name.as_str()), (ORG, "Acme"));
    assert!(acme.warnings[0].contains("Employee"));

    // Once chosen, verify reports the organization and its warnings.
    let chosen = provider(&server, Some(ORG)).verify().await.unwrap();
    assert_eq!(chosen.organization, "Acme");
    assert!(chosen.warnings[0].contains("Employee"));
    assert_eq!(chosen.organizations, []);
}

#[tokio::test]
async fn verify_several_organizations_asks_for_a_choice() {
    let server = server_with("memberships_two.json").await;
    let p = provider(&server, None);
    let identity = p.verify().await.unwrap();
    assert_eq!(identity.organization, "");
    let names: Vec<_> = identity
        .organizations
        .iter()
        .map(|o| o.name.as_str())
        .collect();
    assert_eq!(names, ["Side Org", "Acme"]);
    // Without a choice, syncing asks for the credentials again.
    assert!(matches!(p.catalog().await, Err(ProviderError::Auth(_))));

    let chosen = provider(&server, Some(SIDE_ORG)).verify().await.unwrap();
    assert_eq!(chosen.organization, "Side Org");
    assert_eq!(chosen.warnings, Vec::<String>::new());

    assert!(matches!(
        provider(&server, Some("gone")).verify().await,
        Err(ProviderError::Auth(_))
    ));
}

#[tokio::test]
async fn rejected_token_is_an_auth_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(respond(401, "unauthenticated.json"))
        .mount(&server)
        .await;
    let p = Solidtime::new(&credentials(&server.uri(), "bad"));
    assert_eq!(
        p.verify().await,
        Err(ProviderError::Auth(
            "solidtime rejected the API token".into()
        ))
    );
    assert!(matches!(p.ping().await, Err(ProviderError::Auth(_))));
}

#[tokio::test]
async fn invalid_server_url_fails_without_a_request() {
    let p = Solidtime::new(&credentials("ftp://nope", "token"));
    assert!(matches!(p.verify().await, Err(ProviderError::Auth(m)) if m.contains("URL")));
}

#[tokio::test]
async fn ping_reads_the_profile_only() {
    let (server, p) = setup().await;
    p.ping().await.unwrap();
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn catalog_has_clients_projects_and_tasks_per_project() {
    let (server, p) = setup().await;
    for (name, file) in [
        ("clients", "clients.json"),
        ("projects", "projects.json"),
        ("tasks", "tasks.json"),
    ] {
        mock(&server, "GET", &org(name), respond(200, file)).await;
    }
    let catalog = p.catalog().await.unwrap();
    assert_eq!(catalog.clients[0].name, "Globex");
    let project = |name: &str| catalog.projects.iter().find(|p| p.name == name).unwrap();
    assert!(project("Old Project").archived);
    assert_eq!(
        project("Website").client_id,
        catalog.clients[0].id.clone().into()
    );
    assert_eq!(project("Internal").client_id, None);
    assert_eq!(project("Website").color, Rgb::parse("#ef5350"));
    assert!(catalog.clients.iter().all(|c| c.color.is_none()));

    let active = catalog.active();
    let website_tasks: Vec<_> = active
        .activities
        .iter()
        .filter(|a| a.project_id.as_deref() == Some(WEBSITE))
        .map(|a| a.name.as_str())
        .collect();
    assert_eq!(
        website_tasks,
        ["Design", "Build"],
        "done task Launch excluded"
    );
    assert!(!active.projects.iter().any(|p| p.name == "Old Project"));

    // Archived and done items are requested too (names of old entries).
    assert_eq!(
        requests(&server, "GET", &org("projects")).await[0].1,
        "archived=all&page=1"
    );
    assert_eq!(
        requests(&server, "GET", &org("tasks")).await[0].1,
        "done=all&page=1"
    );
}

#[tokio::test]
async fn catalog_pages_until_the_last_page() {
    let (server, p) = setup().await;
    let page = |n: u32, name: &str| json!({"data": [{"id": format!("c{n}"), "name": name, "is_archived": false}], "meta": {"last_page": 2}});
    for (n, name) in [(1, "One"), (2, "Two")] {
        Mock::given(method("GET"))
            .and(path(org("clients")))
            .and(query_param("page", n.to_string()))
            .respond_with(ResponseTemplate::new(200).set_body_json(page(n, name)))
            .mount(&server)
            .await;
    }
    for name in ["projects", "tasks"] {
        mock(
            &server,
            "GET",
            &org(name),
            ResponseTemplate::new(200).set_body_json(json!({"data": [], "meta": {"last_page": 1}})),
        )
        .await;
    }
    let names: Vec<_> = p
        .catalog()
        .await
        .unwrap()
        .clients
        .into_iter()
        .map(|c| c.name)
        .collect();
    assert_eq!(names, ["One", "Two"]);
}

#[tokio::test]
async fn refused_route_names_the_operation() {
    let (server, p) = setup().await;
    mock(
        &server,
        "GET",
        &org("clients"),
        respond(403, "forbidden.json"),
    )
    .await;
    // The catalog fetches all three lists at once: only clients may fail.
    for (route, fixture) in [("projects", "projects.json"), ("tasks", "tasks.json")] {
        mock(&server, "GET", &org(route), respond(200, fixture)).await;
    }
    let err = p.catalog().await.unwrap_err();
    assert_eq!(
        err,
        ProviderError::Rejected {
            status: 403,
            message: "solidtime does not permit listing clients for your role".into()
        }
    );
}

#[tokio::test]
async fn start_creates_an_entry_without_end_in_whole_utc_seconds() {
    let (server, p) = setup().await;
    project_billable(&server, WEBSITE, true).await;
    mock(
        &server,
        "POST",
        &org("time-entries"),
        respond(201, "entry_running.json"),
    )
    .await;
    let start = at(30, 8, 0) + jiff::SignedDuration::from_millis(750);
    let remote = p.start(&entry(start, None), &target(None)).await.unwrap();
    assert_eq!(remote.key, ENTRY);
    assert_eq!(
        bodies(&server, "POST", &org("time-entries")).await,
        [json!({
            "member_id": MEMBER,
            "project_id": WEBSITE,
            "task_id": DESIGN,
            "start": "2026-11-30T08:00:00Z",
            "billable": true,
            "description": "Design review",
        })]
    );
}

#[tokio::test]
async fn start_retry_adopts_our_running_timer() {
    let (server, p) = setup().await;
    project_billable(&server, WEBSITE, false).await;
    mock(
        &server,
        "POST",
        &org("time-entries"),
        respond(400, "still_running.json"),
    )
    .await;
    mock(&server, "GET", ACTIVE, respond(200, "entry_running.json")).await;
    let remote = p
        .start(&entry(at(30, 8, 0), None), &target(None))
        .await
        .unwrap();
    assert_eq!(remote.key, ENTRY);

    // A different running timer is not ours.
    let err = p
        .start(&entry(at(30, 9, 0), None), &target(None))
        .await
        .unwrap_err();
    assert!(err.message().contains("started elsewhere"), "{err}");
}

#[tokio::test]
async fn start_names_a_timer_running_in_another_organization() {
    let (server, p) = setup().await;
    project_billable(&server, WEBSITE, false).await;
    mock(
        &server,
        "POST",
        &org("time-entries"),
        respond(400, "still_running.json"),
    )
    .await;
    let mut other = fixture("entry_running.json");
    other["data"]["organization_id"] = json!(SIDE_ORG);
    mock(
        &server,
        "GET",
        ACTIVE,
        ResponseTemplate::new(200).set_body_json(other),
    )
    .await;
    let err = p
        .start(&entry(at(30, 8, 0), None), &target(None))
        .await
        .unwrap_err();
    assert!(
        err.message().contains("another solidtime organization"),
        "{err}"
    );
}

#[tokio::test]
async fn unreadable_billable_default_retries_unless_refused() {
    let (server, p) = setup().await;
    mock(
        &server,
        "GET",
        &org(&format!("projects/{WEBSITE}")),
        ResponseTemplate::new(503),
    )
    .await;
    let err = p
        .start(&entry(at(30, 8, 0), None), &target(None))
        .await
        .unwrap_err();
    assert_eq!(err.class(), tt_core::provider::ErrorClass::Retryable);
    assert_eq!(
        bodies(&server, "POST", &org("time-entries")).await,
        Vec::<Value>::new()
    );

    // A project the role cannot read: not billable.
    server.reset().await;
    mock(
        &server,
        "GET",
        "/api/v1/users/me/memberships",
        respond(200, "memberships_one.json"),
    )
    .await;
    mock(
        &server,
        "GET",
        &org(&format!("projects/{WEBSITE}")),
        respond(403, "forbidden.json"),
    )
    .await;
    mock(
        &server,
        "POST",
        &org("time-entries"),
        respond(201, "entry_running.json"),
    )
    .await;
    p.start(&entry(at(30, 8, 0), None), &target(None))
        .await
        .unwrap();
    assert_eq!(
        bodies(&server, "POST", &org("time-entries")).await[0]["billable"],
        false
    );
}

#[tokio::test]
async fn stop_sets_the_end() {
    let (server, p) = setup().await;
    let p_entry = entry_path();
    mock(&server, "PUT", &p_entry, respond(200, "entry_stopped.json")).await;
    let remote = p
        .stop(
            &entry(at(30, 8, 0), Some(at(30, 9, 30))),
            &target(Some(ENTRY)),
        )
        .await
        .unwrap();
    assert_eq!(remote.key, ENTRY);
    assert_eq!(
        bodies(&server, "PUT", &p_entry).await,
        [json!({"end": "2026-11-30T09:30:00Z"})]
    );
    assert!(matches!(
        p.stop(&entry(at(30, 8, 0), Some(at(30, 9, 0))), &target(None))
            .await,
        Err(ProviderError::Unsupported(_))
    ));
}

/// The entry was deleted in solidtime: PUT answers 404 for the time entry.
async fn entry_deleted_remotely(server: &MockServer) {
    mock(
        server,
        "PUT",
        &entry_path(),
        ResponseTemplate::new(404).set_body_json(
            json!({"message": "No query results for model [App\\Models\\TimeEntry] x"}),
        ),
    )
    .await;
    mock(server, "GET", &org("time-entries"), no_entries()).await;
    mock(
        server,
        "POST",
        &org("time-entries"),
        respond(201, "entry_stopped.json"),
    )
    .await;
    project_billable(server, WEBSITE, false).await;
}

#[tokio::test]
async fn stop_or_update_of_a_remotely_deleted_entry_creates_it_again() {
    let (server, p) = setup().await;
    entry_deleted_remotely(&server).await;
    let done = entry(at(30, 8, 0), Some(at(30, 9, 30)));
    p.stop(&done, &target(Some(ENTRY))).await.unwrap();
    p.update(&done, &done, &target(Some(ENTRY))).await.unwrap();
    let posted = bodies(&server, "POST", &org("time-entries")).await;
    assert_eq!(posted.len(), 2);
    assert_eq!(posted[0]["end"], "2026-11-30T09:30:00Z");
}

#[tokio::test]
async fn create_posts_a_completed_entry_unless_it_already_exists() {
    let (server, p) = setup().await;
    project_billable(&server, WEBSITE, false).await;
    Mock::given(method("GET"))
        .and(path(org("time-entries")))
        .and(query_param("start", "2026-11-30T08:00:00Z"))
        .respond_with(respond(200, "entries.json"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(org("time-entries")))
        .and(query_param("start", "2026-11-30T12:00:00Z"))
        .respond_with(no_entries())
        .mount(&server)
        .await;
    mock(
        &server,
        "POST",
        &org("time-entries"),
        respond(201, "entry_stopped.json"),
    )
    .await;

    // Same times as a recorded entry (an earlier attempt): no new entry.
    let remote = p
        .create(&entry(at(30, 8, 0), Some(at(30, 9, 30))), &target(None))
        .await
        .unwrap();
    assert_eq!(remote.key, ENTRY);
    assert_eq!(
        bodies(&server, "POST", &org("time-entries")).await,
        Vec::<Value>::new()
    );
    let (_, query) = &requests(&server, "GET", &org("time-entries")).await[0];
    assert!(query.contains(&format!("member_id={MEMBER}")), "{query}");
    assert!(query.contains("end=2026-11-30T08%3A00%3A01Z"), "{query}");

    // Same times but another project is a different entry.
    let mut other = target(None);
    other.project_id = Some("other".into());
    other.activity_id = None;
    project_billable(&server, "other", false).await;
    p.create(&entry(at(30, 8, 0), Some(at(30, 9, 30))), &other)
        .await
        .unwrap();
    assert_eq!(bodies(&server, "POST", &org("time-entries")).await.len(), 1);

    p.create(&entry(at(30, 12, 0), Some(at(30, 13, 0))), &target(None))
        .await
        .unwrap();
    let posted = bodies(&server, "POST", &org("time-entries")).await;
    assert_eq!(posted[1]["start"], "2026-11-30T12:00:00Z");
    assert_eq!(posted[1]["end"], "2026-11-30T13:00:00Z");
    assert_eq!(posted[1]["billable"], false);
}

#[tokio::test]
async fn update_sends_all_fields_and_billable_only_for_a_new_project() {
    let (server, p) = setup().await;
    project_billable(&server, WEBSITE, true).await;
    let p_entry = entry_path();
    mock(&server, "PUT", &p_entry, respond(200, "entry_stopped.json")).await;

    let t = target(Some(ENTRY));
    let mut before = entry(at(30, 8, 0), Some(at(30, 9, 30)));
    before.targets = vec![t.clone()];
    let mut after = before.clone();
    after.start = at(30, 8, 15);
    after.description = "Review".into();
    p.update(&before, &after, &t).await.unwrap();

    let mut moved = t.clone();
    moved.project_id = Some("other".into());
    moved.activity_id = None;
    before.targets[0].project_id = Some(WEBSITE.into());
    project_billable(&server, "other", true).await;
    p.update(&before, &after, &moved).await.unwrap();

    assert_eq!(
        bodies(&server, "PUT", &p_entry).await,
        [
            json!({
                "start": "2026-11-30T08:15:00Z",
                "end": "2026-11-30T09:30:00Z",
                "project_id": WEBSITE,
                "task_id": DESIGN,
                "description": "Review",
            }),
            json!({
                "start": "2026-11-30T08:15:00Z",
                "end": "2026-11-30T09:30:00Z",
                "project_id": "other",
                "task_id": null,
                "description": "Review",
                "billable": true,
            }),
        ]
    );
}

#[tokio::test]
async fn delete_succeeds_when_already_gone() {
    let (server, p) = setup().await;
    let p_entry = entry_path();
    Mock::given(method("DELETE"))
        .and(path(&p_entry))
        .respond_with(ResponseTemplate::new(204))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    mock(
        &server,
        "DELETE",
        &p_entry,
        ResponseTemplate::new(404).set_body_json(json!({"message": "No query results"})),
    )
    .await;
    let e = entry(at(30, 8, 0), Some(at(30, 9, 0)));
    p.delete(&e, &target(Some(ENTRY))).await.unwrap();
    p.delete(&e, &target(Some(ENTRY))).await.unwrap();
    p.delete(&e, &target(None)).await.unwrap();
    assert_eq!(bodies(&server, "DELETE", &p_entry).await.len(), 2);

    // An unknown organization is not "already gone".
    server.reset().await;
    mock(
        &server,
        "GET",
        "/api/v1/users/me/memberships",
        respond(200, "memberships_one.json"),
    )
    .await;
    mock(
        &server,
        "DELETE",
        &p_entry,
        ResponseTemplate::new(404).set_body_json(
            json!({"message": "No query results for model [App\\Models\\Organization] x"}),
        ),
    )
    .await;
    assert!(p.delete(&e, &target(Some(ENTRY))).await.is_err());
}

async fn no_active(server: &MockServer) {
    mock(server, "GET", ACTIVE, respond(404, "active_none.json")).await;
}

#[tokio::test]
async fn list_looks_back_a_day_and_keeps_overlapping_entries() {
    let (server, p) = setup().await;
    no_active(&server).await;
    mock(
        &server,
        "GET",
        &org("time-entries"),
        respond(200, "entries.json"),
    )
    .await;
    // 08:00–09:30 overlaps [09:00, 10:00); 10:00–11:00 does not.
    let entries = p
        .list(DateRange::new(at(30, 9, 0), at(30, 10, 0)))
        .await
        .unwrap();
    assert_eq!(entries.len(), 1);
    let e = &entries[0];
    assert_eq!(e.remote.key, ENTRY);
    assert_eq!((e.start, e.end), (at(30, 8, 0), Some(at(30, 9, 30))));
    assert_eq!(e.project_id.as_deref(), Some(WEBSITE));
    assert_eq!(e.activity_id.as_deref(), Some(DESIGN));
    assert_eq!(e.description, "Design review");
    assert_eq!(e.kind, EntryKind::Work);

    let (_, query) = &requests(&server, "GET", &org("time-entries")).await[0];
    assert_eq!(
        query,
        &format!(
            "member_id={MEMBER}&start=2026-11-29T09%3A00%3A00Z&end=2026-11-30T10%3A00%3A00Z&limit=500"
        )
    );
}

#[tokio::test]
async fn list_pages_by_moving_the_end_cursor() {
    let (server, p) = setup().await;
    no_active(&server).await;
    // 501 entries, one per minute from 2026-11-30 00:00, newest first.
    let template = fixture("entries.json")["data"][0].clone();
    let item = |i: i64| {
        let mut e = template.clone();
        let start = at(30, 0, 0) + jiff::SignedDuration::from_mins(i);
        e["id"] = json!(format!("e{i}"));
        e["start"] = json!(start.to_string());
        e["end"] = json!((start + jiff::SignedDuration::from_secs(30)).to_string());
        e
    };
    let first: Vec<_> = (1..=500).rev().map(item).collect();
    Mock::given(method("GET"))
        .and(path(org("time-entries")))
        .and(query_param("end", "2026-11-30T23:00:00Z"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"data": first, "meta": {"total": 501}})),
        )
        .mount(&server)
        .await;
    // Next page ends just after the oldest start seen (00:01), so it repeats e1.
    Mock::given(method("GET"))
        .and(path(org("time-entries")))
        .and(query_param("end", "2026-11-30T00:01:01Z"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"data": [item(1), item(0)], "meta": {"total": 2}})),
        )
        .mount(&server)
        .await;
    let entries = p
        .list(DateRange::new(at(30, 0, 0), at(30, 23, 0)))
        .await
        .unwrap();
    assert_eq!(entries.len(), 501);
}

#[tokio::test]
async fn list_continues_when_the_server_returns_smaller_pages() {
    let (server, p) = setup().await;
    no_active(&server).await;
    let all = fixture("entries.json")["data"].clone();
    // One row per page although Stint asks for 500; total says there is more.
    Mock::given(method("GET"))
        .and(path(org("time-entries")))
        .and(query_param("end", "2026-11-30T23:00:00Z"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"data": [all[0]], "meta": {"total": 2}})),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(org("time-entries")))
        .and(query_param("end", "2026-11-30T10:00:01Z"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"data": [all[1]], "meta": {"total": 1}})),
        )
        .mount(&server)
        .await;
    let entries = p
        .list(DateRange::new(at(30, 0, 0), at(30, 23, 0)))
        .await
        .unwrap();
    assert_eq!(entries.len(), 2);
}

/// Lists two weeks with no entries in range and `active` as the running timer.
async fn list_with_active(active: Value) -> Vec<tt_core::provider::RemoteEntry> {
    let (server, p) = setup().await;
    mock(&server, "GET", &org("time-entries"), no_entries()).await;
    mock(
        &server,
        "GET",
        ACTIVE,
        ResponseTemplate::new(200).set_body_json(active),
    )
    .await;
    p.list(DateRange::new(at(14, 0, 0), at(30, 23, 0)))
        .await
        .unwrap()
}

#[tokio::test]
async fn timer_started_in_the_web_app_is_listed_as_running() {
    // Started before the lookback window: found through the active endpoint.
    let entries = list_with_active(fixture("entry_running.json")).await;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].end, None);
    assert_eq!(entries[0].remote.key, ENTRY);
}

#[tokio::test]
async fn running_timer_of_another_organization_is_ignored() {
    let mut other = fixture("entry_running.json");
    other["data"]["organization_id"] = json!(SIDE_ORG);
    assert_eq!(list_with_active(other).await, []);
}

#[tokio::test]
async fn listed_running_entry_skips_the_active_request() {
    let (server, p) = setup().await;
    mock(
        &server,
        "GET",
        &org("time-entries"),
        ResponseTemplate::new(200).set_body_json(
            json!({"data": [fixture("entry_running.json")["data"]], "meta": {"total": 1}}),
        ),
    )
    .await;
    let entries = p
        .list(DateRange::new(at(30, 0, 0), at(30, 23, 0)))
        .await
        .unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(requests(&server, "GET", ACTIVE).await.len(), 0);
}

#[tokio::test]
async fn local_times_match_at_whole_seconds() {
    let (_server, p) = setup().await;
    let t = target(Some(ENTRY));
    let start = at(30, 8, 0) + jiff::SignedDuration::from_millis(400);
    let local = entry(start, Some(at(30, 9, 30)));
    let mut remote = tt_core::provider::RemoteEntry::from_local(&local, &t, RemoteRef::new(ENTRY));
    remote.start = at(30, 8, 0);
    assert!(p.matches_local(&local, &t, &remote));
    // solidtime trims descriptions.
    let mut padded = local.clone();
    padded.description = " Design review \n".into();
    assert!(p.matches_local(&padded, &t, &remote));
    remote.description = "changed".into();
    assert!(!p.matches_local(&local, &t, &remote));
}

#[test]
fn capabilities_and_setup() {
    let p = Solidtime::new(&tt_core::provider::Credentials::new());
    let caps = p.capabilities();
    assert_eq!(caps.sync_modes, [SyncMode::Timer]);
    assert!(!caps.reopen);
    assert_eq!(caps.required_fields, []);
    assert_eq!(caps.max_description_len, Some(5000));
    let setup = p.setup_info();
    let keys: Vec<_> = setup
        .fields
        .iter()
        .map(|f| (f.key.as_str(), f.secret))
        .collect();
    assert_eq!(keys, [("server", false), ("token", true)]);
    assert!(setup.steps.iter().any(|s| s.contains("only once")));
}

#[tokio::test]
async fn too_many_requests_is_a_rate_limit() {
    let server = MockServer::start().await;
    // Verify reads both at once: either answer may come first.
    for p in ["/api/v1/users/me", "/api/v1/users/me/memberships"] {
        mock(
            &server,
            "GET",
            p,
            ResponseTemplate::new(429).insert_header("Retry-After", "42"),
        )
        .await;
    }
    let e = provider(&server, Some(ORG)).verify().await.unwrap_err();
    assert_eq!(
        e,
        ProviderError::RateLimited {
            retry_after: Some(jiff::SignedDuration::from_secs(42)),
            message: "Rate limited by solidtime".into()
        }
    );
}

#[test]
fn plain_http_warns_while_typing() {
    let typed = |server: &str| credential_warnings(&credentials(server, ""));
    assert_eq!(
        typed("http://solidtime.example.com"),
        [tt_core::http::UNENCRYPTED_WARNING]
    );
    for quiet in [
        "",
        "solidtime.example.com",
        "https://app.solidtime.io",
        "http://localhost:8000",
    ] {
        assert_eq!(typed(quiet), Vec::<String>::new(), "{quiet}");
    }
}
