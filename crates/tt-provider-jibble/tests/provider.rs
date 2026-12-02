//! The Jibble provider against wiremock fixtures (`tests/fixtures/`).

use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};
use tt_core::model::{AccountId, EntryKind, RemoteRef, SyncMode, SyncTarget, TimeEntry};
use tt_core::provider::{DateRange, Provider, ProviderError};
use tt_provider_jibble::Hosts;
use tt_provider_jibble::provider::{Jibble, Switch, credentials};
use tt_provider_jibble::timeline::{NEXT_IN, OUT, PREV_IN};
use wiremock::matchers::{method, path, path_regex};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const PERSON: &str = "00000000-0000-4000-8000-000000000001";

fn fixture(name: &str) -> Value {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn ok(name: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(fixture(name))
}

/// Jibble answers rejected writes with 400 and an `error.code`.
fn rejected(name: &str) -> ResponseTemplate {
    ResponseTemplate::new(400).set_body_json(fixture(name))
}

async fn setup() -> (MockServer, Jibble) {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/connect/token"))
        .respond_with(ok("token.json"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/Organizations"))
        .respond_with(ok("organizations.json"))
        .mount(&server)
        .await;
    let creds = credentials("id", "secret");
    let jibble = Jibble::new(Hosts::local(&server.uri()), &creds);
    (server, jibble)
}

fn at(d: u32, h: u32, m: u32) -> Timestamp {
    format!("2026-11-{d:02}T{h:02}:{m:02}:00Z").parse().unwrap()
}

fn target(mode: SyncMode, key: &str) -> SyncTarget {
    SyncTarget {
        project_id: Some("p-1".into()),
        activity_id: Some("a-1".into()),
        request_key: key.into(),
        ..SyncTarget::new(AccountId::new(), mode)
    }
}

fn entry(start: Timestamp, end: Option<Timestamp>) -> TimeEntry {
    let mut e = TimeEntry::started(start);
    e.end = end;
    e.description = "work".into();
    e
}

/// Bodies of requests matching `method` and `path`.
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

async fn accept_writes(server: &MockServer) {
    Mock::given(method("POST"))
        .and(path("/v1/TimeEntries"))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({})))
        .mount(server)
        .await;
    Mock::given(method("PATCH"))
        .and(path_regex(r"^/v1/TimeEntries\(.*\)$"))
        .respond_with(ResponseTemplate::new(204))
        .mount(server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/HourEntries"))
        .respond_with(ResponseTemplate::new(201).set_body_json(fixture("hour_entry_created.json")))
        .mount(server)
        .await;
    Mock::given(method("PATCH"))
        .and(path_regex(r"^/v1/HourEntries\(.*\)$"))
        .respond_with(ResponseTemplate::new(204))
        .mount(server)
        .await;
}

#[tokio::test]
async fn verify_reports_person_org_and_policy_warnings() {
    let (server, jibble) = setup().await;
    Mock::given(method("GET"))
        .and(path(format!("/v1/People({PERSON})")))
        .respond_with(ok("person.json"))
        .mount(&server)
        .await;
    let identity = jibble.verify().await.unwrap();
    assert_eq!(
        (identity.person.as_str(), identity.organization.as_str()),
        ("Test Person", "Example Org")
    );
    assert_eq!(identity.warnings.len(), 1);
    assert!(identity.warnings[0].contains("selfie"));
}

#[tokio::test]
async fn ping_maps_outcomes() {
    let (server, jibble) = setup().await;
    let latest = format!("/v1/People({PERSON})/LatestTimeEntry");
    Mock::given(method("GET"))
        .and(path(latest.clone()))
        .respond_with(ok("latest.json"))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    assert_eq!(jibble.ping().await, Ok(()));
    // No punch yet: Jibble answers 204 without a body.
    Mock::given(method("GET"))
        .and(path(latest.clone()))
        .respond_with(ResponseTemplate::new(204))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    assert_eq!(jibble.ping().await, Ok(()));
    // 404 too is a successful round trip.
    Mock::given(method("GET"))
        .and(path(latest.clone()))
        .respond_with(ResponseTemplate::new(404))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    assert_eq!(jibble.ping().await, Ok(()));
    Mock::given(method("GET"))
        .and(path(latest))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;
    assert!(matches!(jibble.ping().await, Err(ProviderError::Auth(_))));

    let creds = credentials("id", "s");
    let offline = Jibble::new(Hosts::local("http://127.0.0.1:9"), &creds);
    assert!(offline.ping().await.unwrap_err().is_network());
}

#[tokio::test]
async fn catalog_maps_clients_projects_activities() {
    let (server, jibble) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v1/Clients"))
        .respond_with(ok("clients.json"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/Projects"))
        .respond_with(ok("projects.json"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/Activities"))
        .respond_with(ok("activities.json"))
        .mount(&server)
        .await;
    let c = jibble.catalog().await.unwrap();
    assert_eq!(c.clients.len(), 2);
    assert!(c.clients[1].archived);
    assert_eq!(c.project("p-1").unwrap().client_id.as_deref(), Some("c-1"));
    assert_eq!(
        c.project("p-2").unwrap().client_id,
        None,
        "project without client"
    );
    assert!(
        c.activities
            .iter()
            .find(|a| a.id == "a-2")
            .unwrap()
            .archived
    );
    assert_eq!(c.active().activities.len(), 1);
}

#[tokio::test]
async fn start_sends_in_punch_with_client_generated_id() {
    let (server, jibble) = setup().await;
    accept_writes(&server).await;
    let e = entry(at(2, 8, 0), None);
    let t = target(SyncMode::ClockInOut, "op-1");
    let r = jibble.start(&e, &t).await.unwrap();
    let sent = bodies(&server, "POST", "/v1/TimeEntries").await;
    assert_eq!(sent.len(), 1);
    let b = &sent[0];
    assert_eq!(b["id"], r.key.as_str());
    assert_eq!(b["type"], "In");
    assert_eq!(b["personId"], PERSON);
    assert_eq!(b["time"], "2026-11-02T08:00:00Z");
    assert_eq!(
        (
            b["projectId"].as_str(),
            b["activityId"].as_str(),
            b["note"].as_str()
        ),
        (Some("p-1"), Some("a-1"), Some("work"))
    );
    assert_eq!(b["clientType"], "Web");
    assert!(
        b["platform"]["clientVersion"]
            .as_str()
            .unwrap()
            .starts_with("stint")
    );
    // A retry of the same queued operation reuses the id.
    assert_eq!(jibble.start(&e, &t).await.unwrap().key, r.key);
    assert_ne!(
        jibble
            .start(&e, &target(SyncMode::ClockInOut, "op-2"))
            .await
            .unwrap()
            .key,
        r.key
    );
}

#[tokio::test]
async fn duplicate_punch_after_timeout_counts_as_synced() {
    let (server, jibble) = setup().await;
    Mock::given(method("POST"))
        .and(path("/v1/TimeEntries"))
        .respond_with(rejected("error_duplicate_id.json"))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/HourEntries"))
        .respond_with(rejected("error_duplicate_id.json"))
        .mount(&server)
        .await;
    let r = jibble
        .start(
            &entry(at(2, 8, 0), None),
            &target(SyncMode::ClockInOut, "op-1"),
        )
        .await;
    assert!(r.is_ok(), "{r:?}");
    let r = jibble
        .stop(
            &entry(at(2, 8, 0), Some(at(2, 9, 0))),
            &target(SyncMode::HourEntry, "op-2"),
        )
        .await;
    assert!(r.is_ok(), "{r:?}");
}

#[tokio::test]
async fn deleting_a_record_gone_from_jibble_succeeds() {
    // Archiving a missing or already archived record: 400 `not_found`.
    let (server, jibble) = setup().await;
    Mock::given(method("PATCH"))
        .respond_with(rejected("error_not_found.json"))
        .mount(&server)
        .await;
    let mut t = target(SyncMode::ClockInOut, "op");
    t.remote = Some(RemoteRef::new("in-1").with(OUT, "out-1"));
    let e = entry(at(2, 9, 0), Some(at(2, 10, 0)));
    assert_eq!(jibble.delete(&e, &t).await, Ok(()));
    // Editing it is refused with a readable reason.
    let err = jibble.update(&e, &e, &t).await.unwrap_err();
    assert!(
        matches!(&err, ProviderError::Rejected { status: 404, message } if message.starts_with("Jibble no longer has this record")),
        "{err:?}"
    );
}

#[tokio::test]
async fn stop_sends_out_punch() {
    let (server, jibble) = setup().await;
    accept_writes(&server).await;
    let mut t = target(SyncMode::ClockInOut, "op-2");
    t.remote = Some(RemoteRef::new("in-1"));
    let r = jibble
        .stop(&entry(at(2, 8, 0), Some(at(2, 9, 30))), &t)
        .await
        .unwrap();
    let sent = bodies(&server, "POST", "/v1/TimeEntries").await;
    assert_eq!(
        (sent[0]["type"].as_str(), sent[0]["time"].as_str()),
        (Some("Out"), Some("2026-11-02T09:30:00Z"))
    );
    assert_eq!(r.key, "in-1");
    assert_eq!(r.get(OUT), sent[0]["id"].as_str());
}

#[tokio::test]
async fn switch_strategies() {
    let running = {
        let mut t = target(SyncMode::ClockInOut, "stop-op");
        t.remote = Some(RemoteRef::new("in-a"));
        t
    };
    let a = entry(at(2, 8, 0), Some(at(2, 9, 30)));
    let b = entry(at(2, 9, 30), None);
    // Single In (default): one punch, and A is ended by B's In.
    let (server, jibble) = setup().await;
    accept_writes(&server).await;
    assert!(jibble.has_switch());
    let (ra, rb) = jibble
        .switch(&a, &running, &b, &target(SyncMode::ClockInOut, "start-op"))
        .await
        .unwrap();
    let sent = bodies(&server, "POST", "/v1/TimeEntries").await;
    let types: Vec<_> = sent
        .iter()
        .map(|b| (b["type"].clone(), b["time"].clone()))
        .collect();
    assert_eq!(types, [(json!("In"), json!("2026-11-02T09:30:00Z"))]);
    assert_eq!(ra.get(NEXT_IN), Some(rb.key.as_str()));
    assert_eq!(rb.get(PREV_IN), Some("in-a"));
    // Fallback: no native switch; core sends the stop (Out) and start (In).
    let (_server, jibble) = setup().await;
    let jibble = jibble.with_switch(Switch::OutThenIn);
    assert!(!jibble.has_switch());
    // A plain start (nothing running) is one In either way.
    let (server, jibble) = setup().await;
    accept_writes(&server).await;
    jibble
        .with_switch(Switch::OutThenIn)
        .start(&b, &target(SyncMode::ClockInOut, "op"))
        .await
        .unwrap();
    assert_eq!(bodies(&server, "POST", "/v1/TimeEntries").await.len(), 1);
}

#[tokio::test]
async fn update_moves_both_punches_and_delete_archives_them() {
    let (server, jibble) = setup().await;
    accept_writes(&server).await;
    let mut t = target(SyncMode::ClockInOut, "op-3");
    t.remote = Some(RemoteRef::new("in-1").with(OUT, "out-1"));
    let before = entry(at(2, 9, 0), Some(at(2, 10, 0)));
    let mut after = before.clone();
    after.start = at(2, 8, 45);
    after.end = Some(at(2, 10, 15));
    jibble.update(&before, &after, &t).await.unwrap();
    let in_patch = bodies(&server, "PATCH", "/v1/TimeEntries(in-1)").await;
    let out_patch = bodies(&server, "PATCH", "/v1/TimeEntries(out-1)").await;
    assert_eq!(in_patch[0]["time"], "2026-11-02T08:45:00Z");
    assert_eq!(out_patch[0]["time"], "2026-11-02T10:15:00Z");

    jibble.delete(&after, &t).await.unwrap();
    let archived: Vec<_> = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .filter(|r| {
            r.method.as_str() == "PATCH"
                && serde_json::from_slice::<Value>(&r.body).unwrap()["status"] == "Archived"
        })
        .map(|r| r.url.path().to_owned())
        .collect();
    assert_eq!(
        archived,
        ["/v1/TimeEntries(out-1)", "/v1/TimeEntries(in-1)"],
        "Out first: Jibble refuses an Out without an In"
    );
}

#[tokio::test]
async fn validation_rejection_is_not_retried() {
    let (server, jibble) = setup().await;
    Mock::given(method("PATCH"))
        .and(path_regex(r"^/v1/TimeEntries\(.*\)$"))
        .respond_with(rejected("error_future.json"))
        .mount(&server)
        .await;
    let mut t = target(SyncMode::ClockInOut, "op");
    t.remote = Some(RemoteRef::new("in-1").with(OUT, "out-1"));
    let e = entry(at(2, 9, 0), Some(at(2, 10, 0)));
    let err = jibble.update(&e, &e, &t).await.unwrap_err();
    assert_eq!(
        err,
        ProviderError::Rejected {
            status: 400,
            message: "Cannot add time entry for the future".into()
        }
    );
    assert_eq!(err.class(), tt_core::provider::ErrorClass::NonRetryable);
}

#[tokio::test]
async fn rate_limit_waits_for_retry_after() {
    let (server, jibble) = setup().await;
    Mock::given(method("PATCH"))
        .and(path_regex(r"^/v1/TimeEntries\(.*\)$"))
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "42"))
        .mount(&server)
        .await;
    let mut t = target(SyncMode::ClockInOut, "op");
    t.remote = Some(RemoteRef::new("in-1").with(OUT, "out-1"));
    let e = entry(at(2, 9, 0), Some(at(2, 10, 0)));
    let err = jibble.update(&e, &e, &t).await.unwrap_err();
    assert_eq!(
        err.rate_limit_wait(),
        Some(jiff::SignedDuration::from_secs(42))
    );
}

#[tokio::test]
async fn hour_entry_mode_creates_on_stop_dated_on_start_day() {
    let (server, jibble) = setup().await;
    accept_writes(&server).await;
    let t = target(SyncMode::HourEntry, "op");
    // Running entries exist only locally; core sends nothing until stop.
    assert!(jibble.runs_locally(SyncMode::HourEntry));
    assert!(!jibble.runs_locally(SyncMode::ClockInOut));
    // 23:30–00:30 Berlin (22:30–23:30 UTC on Nov 2): dated Nov 2, 1 h.
    let e = entry(at(2, 22, 30), Some(at(2, 23, 30)));
    let r = jibble.stop(&e, &t).await.unwrap();
    assert_eq!(r.key, "h-new");
    let sent = bodies(&server, "POST", "/v1/HourEntries").await;
    assert_eq!(
        (sent[0]["date"].as_str(), sent[0]["duration"].as_str()),
        (Some("2026-11-02"), Some("PT1H"))
    );
    // Jibble requires the device info on hour entries too.
    assert_eq!(sent[0]["platform"]["deviceName"], "Stint");
    assert!(
        sent[0].get("clientType").is_none(),
        "device rules are for punches"
    );
    assert_eq!(sent[0]["personId"], PERSON);
    // 09:10–10:40 → 1 h 30 min.
    jibble
        .stop(
            &entry(at(3, 8, 10), Some(at(3, 9, 40))),
            &target(SyncMode::HourEntry, "op2"),
        )
        .await
        .unwrap();
    let sent = bodies(&server, "POST", "/v1/HourEntries").await;
    assert_eq!(
        (sent[1]["date"].as_str(), sent[1]["duration"].as_str()),
        (Some("2026-11-03"), Some("PT1H30M"))
    );
}

#[tokio::test]
async fn list_builds_timeline_hour_entries_and_locks() {
    let (server, jibble) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v1/TimeEntries"))
        .respond_with(ok("punches.json"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/HourEntries"))
        .respond_with(ok("hour_entries.json"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/PayPeriodSummary"))
        .respond_with(ok("pay_periods.json"))
        .mount(&server)
        .await;
    let list = jibble
        .list(DateRange::new(at(2, 0, 0), at(4, 0, 0)))
        .await
        .unwrap();
    let find = |k: &str| list.iter().find(|e| e.remote.key == k).unwrap();
    let a = find("in-a");
    assert_eq!(
        (a.start, a.end, a.remote.get(NEXT_IN)),
        (at(2, 8, 0), Some(at(2, 9, 30)), Some("in-b"))
    );
    assert!(a.locked, "Nov 2 is in an approved period");
    let b = find("in-b");
    assert_eq!(
        (b.end, b.remote.get(OUT)),
        (Some(at(2, 11, 0)), Some("out-b"))
    );
    assert!(find("in-gone").deleted);
    let h = find("h-1");
    assert_eq!(h.sync_mode, SyncMode::HourEntry);
    // Midnight Berlin on Nov 3 is 23:00 UTC on Nov 2.
    assert_eq!((h.start, h.end), (at(2, 23, 0), Some(at(3, 0, 30))));
    assert!(!h.locked);
    assert_eq!(h.kind, EntryKind::Work);
    // Dates are widened by a day for the org's zone.
    let req = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .find(|r| r.url.path() == "/v1/TimeEntries")
        .unwrap();
    let filter = req
        .url
        .query_pairs()
        .find(|(k, _)| k == "$filter")
        .unwrap()
        .1
        .into_owned();
    assert_eq!(
        filter,
        format!(
            "belongsToDate ge 2026-11-01 and belongsToDate le 2026-11-05 and personId eq {PERSON}"
        )
    );
}

#[tokio::test]
async fn foreign_changes() {
    let (server, jibble) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v1/TimeEntries"))
        .respond_with(ok("punches.json"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/HourEntries"))
        .respond_with(ok("hour_entries.json"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/PayPeriodSummary"))
        .respond_with(ok("pay_periods.json"))
        .mount(&server)
        .await;
    let list = jibble
        .list(DateRange::new(at(2, 0, 0), at(4, 0, 0)))
        .await
        .unwrap();
    let find = |k: &str| list.iter().find(|e| e.remote.key == k).unwrap();
    // Jibble names no editor: an unlocked record is restored like an own edit.
    assert!(!jibble.is_foreign_change(find("h-1")), "own edit");
    assert!(jibble.is_foreign_change(find("h-locked")), "locked record");
    assert!(jibble.is_foreign_change(find("in-a")), "approved period");
}

#[tokio::test]
async fn hour_entries_compare_by_date_and_duration() {
    let (server, jibble) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v1/TimeEntries"))
        .respond_with(ok("punches.json"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/HourEntries"))
        .respond_with(ok("hour_entries.json"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/PayPeriodSummary"))
        .respond_with(ok("pay_periods.json"))
        .mount(&server)
        .await;
    let list = jibble
        .list(DateRange::new(at(2, 0, 0), at(4, 0, 0)))
        .await
        .unwrap();
    let h = list.iter().find(|e| e.remote.key == "h-1").unwrap();
    // Local 09:10–10:40 Berlin on Nov 3 = 08:10–09:40 UTC.
    let mut local = entry(at(3, 8, 10), Some(at(3, 9, 40)));
    local.description = "hours".into();
    let mut t = target(SyncMode::HourEntry, "");
    t.activity_id = None;
    assert!(jibble.matches_local(&local, &t, h));
    local.end = Some(at(3, 9, 50));
    assert!(!jibble.matches_local(&local, &t, h), "duration differs");
    // Punch times compare at whole seconds.
    let a = list.iter().find(|e| e.remote.key == "in-b").unwrap();
    let mut punch_local = entry(a.start + SignedDuration::from_millis(400), a.end);
    punch_local.description = "B".into();
    let mut tp = target(SyncMode::ClockInOut, "");
    tp.project_id = Some("p-2".into());
    tp.activity_id = None;
    assert!(jibble.matches_local(&punch_local, &tp, a));
}

/// PATCH bodies per path, in order.
async fn patched_paths(server: &MockServer) -> Vec<String> {
    patches(server).await.into_iter().map(|p| p.0).collect()
}

async fn patches(server: &MockServer) -> Vec<(String, Value)> {
    server
        .received_requests()
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|r| r.method.as_str() == "PATCH")
        .map(|r| {
            (
                r.url.path().to_owned(),
                serde_json::from_slice(&r.body).unwrap_or(Value::Null),
            )
        })
        .collect()
}

#[tokio::test]
async fn delete_entry_followed_by_switch_keeps_next_in() {
    // A 09:00–10:30, B 10:30–12:00: deleting A archives only A's In.
    let (server, jibble) = setup().await;
    accept_writes(&server).await;
    let mut t = target(SyncMode::ClockInOut, "del");
    t.remote = Some(RemoteRef::new("in-a").with(NEXT_IN, "in-b"));
    jibble
        .delete(&entry(at(2, 8, 0), Some(at(2, 9, 30))), &t)
        .await
        .unwrap();
    assert_eq!(
        patches(&server).await,
        [(
            "/v1/TimeEntries(in-a)".to_owned(),
            json!({"status": "Archived"})
        )]
    );
    assert_eq!(
        bodies(&server, "POST", "/v1/TimeEntries").await,
        Vec::<Value>::new()
    );
}

#[tokio::test]
async fn delete_entry_started_by_switch_keeps_previous_end() {
    // Deleting B: its In goes, its Out moves to 10:30 and ends A there.
    let (server, jibble) = setup().await;
    accept_writes(&server).await;
    let mut t = target(SyncMode::ClockInOut, "del");
    t.remote = Some(
        RemoteRef::new("in-b")
            .with(PREV_IN, "in-a")
            .with(OUT, "out-b"),
    );
    jibble
        .delete(&entry(at(2, 9, 30), Some(at(2, 11, 0))), &t)
        .await
        .unwrap();
    assert_eq!(
        patches(&server).await,
        [
            (
                "/v1/TimeEntries(in-b)".to_owned(),
                json!({"status": "Archived"})
            ),
            (
                "/v1/TimeEntries(out-b)".to_owned(),
                json!({"time": "2026-11-02T09:30:00Z"})
            ),
        ]
    );
}

#[tokio::test]
async fn clock_out_elsewhere_while_running_is_undone() {
    // Running locally since 08:00; the pull saw an Out at 10:00 from the phone.
    let (server, jibble) = setup().await;
    accept_writes(&server).await;
    let mut t = target(SyncMode::ClockInOut, "restore");
    t.remote = Some(RemoteRef::new("in-1"));
    let after = entry(at(2, 8, 0), None);
    let mut before = after.clone();
    before.end = Some(at(2, 10, 0));
    before.targets = vec![SyncTarget {
        remote: Some(RemoteRef::new("in-1").with(OUT, "phone-out")),
        ..t.clone()
    }];
    let r = jibble.update(&before, &after, &t).await.unwrap();
    let p = patches(&server).await;
    assert!(
        p.contains(&(
            "/v1/TimeEntries(phone-out)".to_owned(),
            json!({"status": "Archived"})
        )),
        "{p:?}"
    );
    assert_eq!(r.get(OUT), None, "still running");
}

#[tokio::test]
async fn hour_entries_are_offered_and_used_for_backfill() {
    let (_server, jibble) = setup().await;
    assert_eq!(
        jibble.capabilities().sync_modes,
        [SyncMode::ClockInOut, SyncMode::HourEntry]
    );
    assert_eq!(
        jibble.backfill_sync_mode(SyncMode::ClockInOut),
        SyncMode::HourEntry
    );
}

#[tokio::test]
async fn moving_an_entry_keeps_jibbles_punch_order() {
    // Jibble refuses an In after its Out: moving later moves the Out first.
    let (server, jibble) = setup().await;
    accept_writes(&server).await;
    let mut t = target(SyncMode::ClockInOut, "op");
    t.remote = Some(RemoteRef::new("in-1").with(OUT, "out-1"));
    let before = entry(at(2, 9, 0), Some(at(2, 10, 0)));
    let later = entry(at(2, 10, 30), Some(at(2, 11, 30)));
    jibble.update(&before, &later, &t).await.unwrap();
    assert_eq!(
        patched_paths(&server).await,
        ["/v1/TimeEntries(out-1)", "/v1/TimeEntries(in-1)"]
    );
    // Earlier: the In first.
    let (server, jibble) = setup().await;
    accept_writes(&server).await;
    jibble.update(&later, &before, &t).await.unwrap();
    assert_eq!(
        patched_paths(&server).await,
        ["/v1/TimeEntries(in-1)", "/v1/TimeEntries(out-1)"]
    );
    // Reopened with a start past the old end: the Out goes first.
    let (server, jibble) = setup().await;
    accept_writes(&server).await;
    let reopened = entry(at(2, 10, 30), None);
    let r = jibble.update(&before, &reopened, &t).await.unwrap();
    assert_eq!(
        patched_paths(&server).await,
        ["/v1/TimeEntries(out-1)", "/v1/TimeEntries(in-1)"]
    );
    assert_eq!(r.get(OUT), None);
}
