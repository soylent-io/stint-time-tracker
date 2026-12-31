//! The Kimai provider against wiremock fixtures (`tests/fixtures/`).

use jiff::Timestamp;
use serde_json::{Value, json};
use tt_core::model::{AccountId, RemoteRef, Rgb, SyncMode, SyncTarget, TimeEntry};
use tt_core::provider::{DateRange, Provider, ProviderError, RequiredField};
use tt_provider_kimai::Kimai;
use tt_provider_kimai::provider::credentials;
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const SHEETS: &str = "/api/timesheets";
const SHEET: &str = "/api/timesheets/1";
const ACTIVE: &str = "/api/timesheets/active";

fn fixture(name: &str) -> Value {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn respond(status: u16, name: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_json(fixture(name))
}

fn empty() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!([]))
}

async fn mock(server: &MockServer, m: &str, p: &str, resp: ResponseTemplate) {
    Mock::given(method(m))
        .and(path(p))
        .respond_with(resp)
        .mount(server)
        .await;
}

/// A server answering `users/me` for token "token" only.
async fn setup() -> (MockServer, Kimai) {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/users/me"))
        .and(header("authorization", "Bearer token"))
        .respond_with(respond(200, "me.json"))
        .mount(&server)
        .await;
    let kimai = Kimai::new(&credentials(&server.uri(), "token"));
    (server, kimai)
}

fn at(h: u32, m: u32) -> Timestamp {
    format!("2026-11-02T{h:02}:{m:02}:00Z").parse().unwrap()
}

/// Monday 2 Nov 2026, 00:00–24:00 UTC.
fn monday() -> DateRange {
    DateRange::new(at(0, 0), "2026-11-03T00:00:00Z".parse().unwrap())
}

fn monday_to_wednesday() -> DateRange {
    DateRange::new(at(0, 0), "2026-11-05T00:00:00Z".parse().unwrap())
}

fn target(remote: Option<&str>) -> SyncTarget {
    SyncTarget {
        remote: remote.map(RemoteRef::new),
        project_id: Some("1".into()),
        activity_id: Some("2".into()),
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

/// Every date-time Stint sends is local wall-clock time without offset.
fn assert_no_offset(body: &Value) {
    for key in ["begin", "end"] {
        if let Some(s) = body.get(key).and_then(Value::as_str) {
            assert_eq!(s.len(), 19, "{key}: {s}");
            assert!(
                !s.ends_with('Z') && !s[10..].contains(['+', '-']),
                "{key}: {s}"
            );
        }
    }
}

#[tokio::test]
async fn verify_returns_name_and_server() {
    let (server, kimai) = setup().await;
    mock(&server, "GET", "/api/version", respond(200, "version.json")).await;
    let identity = kimai.verify().await.unwrap();
    // No alias set: the username.
    assert_eq!(identity.person, "ada");
    let host = server.uri().trim_start_matches("http://").to_owned();
    assert_eq!(identity.organization, host);
    // 127.0.0.1 is this computer: no warning.
    assert_eq!(identity.warnings, Vec::<String>::new());
}

#[tokio::test]
async fn verify_works_without_the_version_endpoint() {
    let (_server, kimai) = setup().await;
    assert_eq!(kimai.verify().await.unwrap().person, "ada");
}

#[tokio::test]
async fn wrong_token_is_an_auth_error() {
    let (server, _) = setup().await;
    mock(&server, "GET", "/api/users/me", ResponseTemplate::new(401)).await;
    let kimai = Kimai::new(&credentials(&server.uri(), "wrong"));
    let e = kimai.verify().await.unwrap_err();
    assert_eq!(
        e,
        ProviderError::Auth("Kimai rejected the API token".into())
    );
}

#[tokio::test]
async fn unreachable_server_is_a_network_error() {
    let kimai = Kimai::new(&credentials("http://127.0.0.1:9", "token"));
    let e = kimai.verify().await.unwrap_err();
    assert!(e.is_network(), "{e:?}");
    assert!(kimai.ping().await.unwrap_err().is_network());
}

#[tokio::test]
async fn invalid_url_is_reported_without_a_request() {
    let kimai = Kimai::new(&credentials("ftp://kimai.example.com", "token"));
    let e = kimai.verify().await.unwrap_err();
    assert_eq!(e.message(), "the Kimai server URL is not valid");
}

#[tokio::test]
async fn login_redirect_points_at_the_url() {
    let server = MockServer::start().await;
    mock(
        &server,
        "GET",
        "/kimai/api/users/me",
        ResponseTemplate::new(302).insert_header("location", "/kimai/en/login"),
    )
    .await;
    let kimai = Kimai::new(&credentials(&format!("{}/kimai/", server.uri()), "token"));
    let e = kimai.verify().await.unwrap_err();
    assert!(e.message().contains("check the Kimai server URL"), "{e:?}");
}

#[tokio::test]
async fn ping_uses_the_ping_endpoint() {
    let (server, kimai) = setup().await;
    Mock::given(method("GET"))
        .and(path("/api/ping"))
        .and(header("authorization", "Bearer token"))
        .respond_with(respond(200, "ping.json"))
        .expect(1)
        .mount(&server)
        .await;
    kimai.ping().await.unwrap();
}

#[test]
fn setup_info_and_capabilities() {
    let kimai = Kimai::new(&credentials("", ""));
    let info = kimai.setup_info();
    assert_eq!(info.display_name, "Kimai");
    let keys: Vec<_> = info
        .fields
        .iter()
        .map(|f| (f.key.as_str(), f.secret))
        .collect();
    assert_eq!(keys, [("server", false), ("token", true)]);
    assert!(info.steps.iter().any(|s| s.contains("API access")));
    let caps = kimai.capabilities();
    assert_eq!(
        caps.required_fields,
        [RequiredField::Project, RequiredField::Activity]
    );
    assert_eq!(caps.sync_modes, [SyncMode::Timer]);
    assert!(!caps.reopen);
    assert!(!caps.breaks);
}

async fn mount_catalog(server: &MockServer) {
    for (p, visible, file) in [
        ("/api/customers", "3", "customers_all.json"),
        ("/api/customers", "1", "customers_visible.json"),
        ("/api/projects", "3", "projects_all.json"),
        ("/api/projects", "1", "projects_visible.json"),
        ("/api/activities", "3", "activities_all.json"),
        ("/api/activities", "1", "activities_visible.json"),
    ] {
        Mock::given(method("GET"))
            .and(path(p))
            .and(query_param("visible", visible))
            .respond_with(respond(200, file))
            .mount(server)
            .await;
    }
}

#[tokio::test]
async fn catalog_maps_customers_projects_and_scoped_activities() {
    let (server, kimai) = setup().await;
    mount_catalog(&server).await;
    let catalog = kimai.catalog().await.unwrap();
    let clients: Vec<_> = catalog
        .clients
        .iter()
        .map(|c| (c.id.as_str(), c.name.as_str(), c.archived))
        .collect();
    assert_eq!(clients, [("1", "Acme", false), ("2", "Old Customer", true)]);
    // Unset colors: the color Kimai shows ("color-safe").
    assert_eq!(catalog.clients[0].color, Rgb::parse("#041fd1"));
    let website = catalog.projects.iter().find(|p| p.id == "1").unwrap();
    assert_eq!(website.color, Rgb::parse("#FF9800"));
    let projects: Vec<_> = catalog
        .projects
        .iter()
        .map(|p| (p.id.as_str(), p.client_id.as_deref(), p.archived))
        .collect();
    assert_eq!(
        projects,
        [
            ("2", Some("2"), true),
            // Visible, but its customer is hidden.
            ("3", Some("2"), true),
            ("1", Some("1"), false),
        ]
    );
    let activities: Vec<_> = catalog
        .activities
        .iter()
        .map(|a| (a.name.as_str(), a.project_id.as_deref(), a.archived))
        .collect();
    assert_eq!(
        activities,
        [
            // Its project is hidden.
            ("Cleanup", Some("2"), true),
            // Project-specific: only for Website.
            ("Design", Some("1"), false),
            // Hidden.
            ("Legacy", None, true),
            // Global: offered for every project.
            ("Meeting", None, false),
        ]
    );
    // Hidden items are excluded from what the forms offer.
    let active = catalog.active();
    assert_eq!(active.clients.len(), 1);
    assert_eq!(active.projects.len(), 1);
    assert_eq!(active.activities.len(), 2);
    // Ended projects too, for old entries' names.
    let all_projects = requests(&server, "GET", "/api/projects").await;
    assert!(
        all_projects
            .iter()
            .any(|(_, q)| q.contains("visible=3") && q.contains("ignoreDates=1"))
    );
}

#[tokio::test]
async fn start_posts_local_time_without_end() {
    let (server, kimai) = setup().await;
    mock(&server, "GET", SHEETS, empty()).await;
    mock(
        &server,
        "POST",
        SHEETS,
        respond(200, "timesheet_running.json"),
    )
    .await;
    let remote = kimai
        .start(
            &entry(at(9, 0) + jiff::SignedDuration::from_secs(42), None),
            &target(None),
        )
        .await
        .unwrap();
    assert_eq!(remote, RemoteRef::new("1"));
    let sent = bodies(&server, "POST", SHEETS).await;
    assert_eq!(
        sent,
        [json!({
            // 09:00:42 UTC is 10:00 in Berlin, sent to the minute.
            "begin": "2026-11-02T10:00:00",
            "project": 1,
            "activity": 2,
            "description": "Design review",
        })]
    );
    assert_no_offset(&sent[0]);
}

#[tokio::test]
async fn retried_start_reuses_the_timesheet_from_the_first_attempt() {
    let (server, kimai) = setup().await;
    Mock::given(method("GET"))
        .and(path(SHEETS))
        .and(query_param("begin", "2026-11-02T10:00:00"))
        .and(query_param("end", "2026-11-02T10:00:00"))
        .and(query_param("project", "1"))
        .and(query_param("activity", "2"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!([fixture("timesheet_running.json")])),
        )
        .mount(&server)
        .await;
    let remote = kimai
        .start(&entry(at(9, 0), None), &target(None))
        .await
        .unwrap();
    assert_eq!(remote, RemoteRef::new("1"));
    assert_eq!(bodies(&server, "POST", SHEETS).await, Vec::<Value>::new());
}

#[tokio::test]
async fn start_without_activity_sends_nothing() {
    let (server, kimai) = setup().await;
    let t = SyncTarget {
        activity_id: None,
        ..target(None)
    };
    let e = kimai.start(&entry(at(9, 0), None), &t).await.unwrap_err();
    assert_eq!(e.class(), tt_core::provider::ErrorClass::NonRetryable);
    assert_eq!(bodies(&server, "POST", SHEETS).await, Vec::<Value>::new());
}

#[tokio::test]
async fn stop_sets_the_end_in_local_time() {
    let (server, kimai) = setup().await;
    mock(
        &server,
        "PATCH",
        SHEET,
        respond(200, "timesheet_stopped.json"),
    )
    .await;
    let remote = kimai
        .stop(&entry(at(9, 0), Some(at(10, 30))), &target(Some("1")))
        .await
        .unwrap();
    assert_eq!(remote, RemoteRef::new("1"));
    let sent = bodies(&server, "PATCH", SHEET).await;
    assert_eq!(sent, [json!({"end": "2026-11-02T11:30:00"})]);
}

#[tokio::test]
async fn stop_of_a_timesheet_deleted_in_kimai_creates_it_again() {
    let (server, kimai) = setup().await;
    mock(&server, "PATCH", SHEET, respond(404, "not_found.json")).await;
    mock(&server, "GET", SHEETS, empty()).await;
    mock(
        &server,
        "POST",
        SHEETS,
        ResponseTemplate::new(200).set_body_json(json!({"id": 50, "begin": "2026-11-02T10:00:00+0100", "end": "2026-11-02T11:30:00+0100"})),
    )
    .await;
    let remote = kimai
        .stop(&entry(at(9, 0), Some(at(10, 30))), &target(Some("1")))
        .await
        .unwrap();
    assert_eq!(remote, RemoteRef::new("50"));
    let sent = bodies(&server, "POST", SHEETS).await;
    assert_eq!(sent[0]["end"], "2026-11-02T11:30:00");
}

#[tokio::test]
async fn create_posts_begin_and_end() {
    let (server, kimai) = setup().await;
    mock(&server, "GET", SHEETS, empty()).await;
    mock(
        &server,
        "POST",
        SHEETS,
        respond(200, "timesheet_stopped.json"),
    )
    .await;
    kimai
        .create(&entry(at(9, 0), Some(at(10, 30))), &target(None))
        .await
        .unwrap();
    let sent = bodies(&server, "POST", SHEETS).await;
    assert_eq!(
        sent,
        [json!({
            "begin": "2026-11-02T10:00:00",
            "end": "2026-11-02T11:30:00",
            "project": 1,
            "activity": 2,
            "description": "Design review",
        })]
    );
    assert_no_offset(&sent[0]);
}

#[tokio::test]
async fn edit_patches_the_timesheet() {
    let (server, kimai) = setup().await;
    mock(
        &server,
        "PATCH",
        SHEET,
        respond(200, "timesheet_stopped.json"),
    )
    .await;
    let before = entry(at(9, 0), Some(at(10, 30)));
    let after = entry(at(9, 0), Some(at(11, 0)));
    kimai
        .update(&before, &after, &target(Some("1")))
        .await
        .unwrap();
    let sent = bodies(&server, "PATCH", SHEET).await;
    assert_eq!(
        sent,
        [json!({
            "begin": "2026-11-02T10:00:00",
            "end": "2026-11-02T12:00:00",
            "project": 1,
            "activity": 2,
            "description": "Design review",
        })]
    );
}

#[tokio::test]
async fn restoring_a_running_entry_clears_the_end() {
    let (server, kimai) = setup().await;
    mock(
        &server,
        "PATCH",
        SHEET,
        respond(200, "timesheet_running.json"),
    )
    .await;
    // Kimai has it stopped (e.g. in the web UI); locally it still runs.
    kimai
        .update(
            &entry(at(9, 0), Some(at(9, 30))),
            &entry(at(9, 0), None),
            &target(Some("1")),
        )
        .await
        .unwrap();
    let sent = bodies(&server, "PATCH", SHEET).await;
    assert_eq!(sent[0]["end"], Value::Null);
    assert!(sent[0].as_object().unwrap().contains_key("end"));
}

#[tokio::test]
async fn html_404_is_not_a_deleted_timesheet() {
    let (server, kimai) = setup().await;
    mock(
        &server,
        "DELETE",
        SHEET,
        ResponseTemplate::new(404).set_body_string("<html>Not Found</html>"),
    )
    .await;
    let e = kimai
        .delete(&entry(at(9, 0), Some(at(10, 0))), &target(Some("1")))
        .await
        .unwrap_err();
    assert!(e.message().contains("check the Kimai server URL"), "{e:?}");
}

#[tokio::test]
async fn form_errors_are_rejections() {
    // Kimai answers 400; a 200 with the same body is handled the same way.
    for status in [400, 200] {
        let (server, kimai) = setup().await;
        mock(&server, "PATCH", SHEET, respond(status, "form_error.json")).await;
        let e = kimai
            .update(
                &entry(at(9, 0), Some(at(10, 0))),
                &entry(at(9, 0), Some(at(8, 0))),
                &target(Some("1")),
            )
            .await
            .unwrap_err();
        assert_eq!(
            e,
            ProviderError::Rejected {
                status: 400,
                message: "changing a timesheet: Validation Failed: The end date must not be earlier than the start date.".into()
            },
            "status {status}"
        );
    }
}

#[tokio::test]
async fn delete_succeeds_when_already_gone() {
    let (server, kimai) = setup().await;
    Mock::given(method("DELETE"))
        .and(path(SHEET))
        .respond_with(ResponseTemplate::new(204))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    mock(&server, "DELETE", SHEET, respond(404, "not_found.json")).await;
    let e = entry(at(9, 0), Some(at(10, 0)));
    kimai.delete(&e, &target(Some("1"))).await.unwrap();
    kimai.delete(&e, &target(Some("1"))).await.unwrap();
    kimai.delete(&e, &target(None)).await.unwrap();
    assert_eq!(requests(&server, "DELETE", SHEET).await.len(), 2);
}

#[tokio::test]
async fn list_reads_utc_times_and_widens_the_query() {
    let (server, kimai) = setup().await;
    mock(&server, "GET", SHEETS, respond(200, "timesheets.json")).await;
    mock(&server, "GET", ACTIVE, empty()).await;
    let range = monday();
    let list = kimai.list(range).await.unwrap();
    let got: Vec<_> = list
        .iter()
        .map(|e| {
            (
                e.remote.key.as_str(),
                e.start,
                e.end,
                e.description.as_str(),
                e.locked,
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            ("3", at(15, 0), Some(at(15, 11)), "secs", false),
            ("2", at(14, 0), Some(at(15, 0)), "", false),
            ("1", at(9, 0), Some(at(10, 30)), "Design review", false),
            // 23:00–00:30 Berlin is 22:00–23:30 UTC on Sunday: outside the range.
        ]
    );
    assert_eq!(list[2].project_id.as_deref(), Some("1"));
    assert_eq!(list[2].activity_id.as_deref(), Some("2"));
    // Begin filter from a day earlier, in Berlin time; end inclusive.
    let (_, query) = &requests(&server, "GET", SHEETS).await[0];
    assert!(query.contains("begin=2026-11-01T01%3A00%3A00"), "{query}");
    assert!(query.contains("end=2026-11-03T01%3A00%3A00"), "{query}");
    assert!(query.contains("size=500"), "{query}");
}

#[tokio::test]
async fn list_pages_by_moving_the_end_cursor() {
    let (server, kimai) = setup().await;
    // A full page, newest first, all at 11:00 Berlin (10:00 UTC).
    let page: Vec<Value> = (0..500)
        .map(|i| json!({"id": 1000 + i, "begin": "2026-11-02T11:00:00+0100", "end": "2026-11-02T11:01:00+0100", "project": 1, "activity": 2}))
        .collect();
    Mock::given(method("GET"))
        .and(path(SHEETS))
        .and(query_param("end", "2026-11-03T01:00:00"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page))
        .mount(&server)
        .await;
    // The next request ends at the oldest begin seen.
    Mock::given(method("GET"))
        .and(path(SHEETS))
        .and(query_param("end", "2026-11-02T11:00:00"))
        .respond_with(respond(200, "timesheets.json"))
        .mount(&server)
        .await;
    mock(&server, "GET", ACTIVE, empty()).await;
    assert_eq!(kimai.list(monday()).await.unwrap().len(), 503);
    let queries = requests(&server, "GET", SHEETS).await;
    assert_eq!(queries.len(), 2);
    assert!(
        queries[0].1.contains("orderBy=begin&order=DESC"),
        "{}",
        queries[0].1
    );
}

#[tokio::test]
async fn timesheets_with_unreadable_times_are_skipped() {
    let (server, kimai) = setup().await;
    mock(
        &server,
        "GET",
        SHEETS,
        ResponseTemplate::new(200).set_body_json(json!([
            {"id": 1, "begin": "2026-11-02T10:00:00+0100", "end": "soon", "project": 1, "activity": 2},
            {"id": 2, "begin": "", "end": null, "project": 1, "activity": 2},
            {"id": 3, "begin": "2026-11-02T10:00:00+0100", "end": "2026-11-02T11:00:00+0100", "project": 1, "activity": 2},
        ])),
    )
    .await;
    mock(&server, "GET", ACTIVE, empty()).await;
    let keys: Vec<_> = kimai
        .list(monday())
        .await
        .unwrap()
        .into_iter()
        .map(|e| e.remote.key)
        .collect();
    assert_eq!(keys, ["3"]);
}

#[tokio::test]
async fn timer_started_in_the_web_ui_is_listed_as_running() {
    let (server, kimai) = setup().await;
    mock(&server, "GET", SHEETS, empty()).await;
    mock(&server, "GET", ACTIVE, respond(200, "active.json")).await;
    let range = monday();
    let list = kimai.list(range).await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].remote.key, "1");
    assert_eq!(list[0].start, at(9, 0));
    assert_eq!(list[0].end, None);
    assert_eq!(list[0].project_id.as_deref(), Some("1"));
    assert_eq!(list[0].activity_id.as_deref(), Some("2"));
}

#[tokio::test]
async fn several_running_timesheets_list_the_newest_first() {
    let (server, kimai) = setup().await;
    mock(&server, "GET", SHEETS, respond(200, "timesheets.json")).await;
    mock(&server, "GET", ACTIVE, respond(200, "active_two.json")).await;
    let range = monday_to_wednesday();
    let keys: Vec<_> = kimai
        .list(range)
        .await
        .unwrap()
        .into_iter()
        .map(|e| e.remote.key)
        .collect();
    assert_eq!(keys, ["9", "8", "3", "2", "1"]);
}

#[tokio::test]
async fn sync_imports_only_the_newest_running_timesheet() {
    use tt_core::store::Store;
    use tt_core::sync::merge::merge;
    let (server, kimai) = setup().await;
    mock(&server, "GET", SHEETS, empty()).await;
    mock(&server, "GET", ACTIVE, respond(200, "active_two.json")).await;
    let range = monday_to_wednesday();
    let remote = kimai.list(range).await.unwrap();
    let store = Store::open_in_memory().unwrap();
    let account = tt_core::model::Account {
        id: AccountId::new(),
        kind: tt_core::model::ProviderKind::new("kimai"),
        display_name: "Kimai".into(),
        identity: tt_core::model::Identity::default(),
        default_sync_mode: SyncMode::Timer,
        needs_attention: None,
        created_at: at(8, 0),
    };
    store.insert_account(&account).unwrap();
    let account = account.id;
    let report = merge(&store, &kimai, account, range, &remote, true, at(16, 0)).unwrap();
    assert_eq!(report.imported, 1);
    let running = store.running_entry().unwrap().expect("imported as running");
    assert_eq!(running.description, "multi 2");
}

#[test]
fn start_and_edit_forms_require_project_and_activity() {
    use tt_core::timer::{StartRequest, TimeError, check_capabilities, check_edit};
    let caps = Kimai::new(&credentials("", "")).capabilities();
    let now = at(9, 0);
    let no_activity = StartRequest {
        project: Some("Website".into()),
        ..StartRequest::default()
    };
    let e = check_capabilities(&no_activity, now, now, &caps, "Kimai").unwrap_err();
    assert_eq!(e, TimeError::Required(RequiredField::Activity));
    assert_eq!(e.to_string(), "An activity is required.");
    let complete = StartRequest {
        activity: Some("Design".into()),
        ..no_activity
    };
    assert_eq!(
        check_capabilities(&complete, now, now, &caps, "Kimai"),
        Ok(())
    );
    let mut before = entry(at(7, 0), Some(at(8, 0)));
    before.project = Some("Website".into());
    before.activity = Some("Design".into());
    let after = TimeEntry {
        activity: None,
        ..before.clone()
    };
    assert_eq!(
        check_edit(&before, &after, now, &caps, "Kimai"),
        Err(TimeError::Required(RequiredField::Activity))
    );
}

#[tokio::test]
async fn too_many_requests_is_a_rate_limit() {
    let (server, kimai) = setup().await;
    mock(
        &server,
        "GET",
        SHEETS,
        ResponseTemplate::new(429).insert_header("Retry-After", "90"),
    )
    .await;
    let e = kimai.list(monday()).await.unwrap_err();
    assert_eq!(
        e,
        ProviderError::RateLimited {
            retry_after: Some(jiff::SignedDuration::from_secs(90)),
            message: "Rate limited by Kimai".into()
        }
    );
}
