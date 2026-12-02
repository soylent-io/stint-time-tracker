//! Jibble breaks against wiremock fixtures (shape unconfirmed: `API_NOTES.md` B1–B4).

use serde_json::{Value, json};
use tt_core::model::{AccountId, EntryKind, RemoteRef, SyncMode, SyncTarget, TimeEntry};
use tt_core::provider::{DateRange, Provider, ProviderError};
use tt_provider_jibble::Hosts;
use tt_provider_jibble::provider::{Jibble, credentials};
use tt_provider_jibble::timeline::{NEXT_IN, OUT};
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

/// Jibble with breaks on, a token, settings and an empty catalog.
async fn setup(person: &str) -> (MockServer, Jibble) {
    let server = MockServer::start().await;
    for (p, f) in [
        ("/connect/token", "token.json"),
        ("/v1/Organizations", "organizations.json"),
        ("/v1/Schedules", "schedules.json"),
    ] {
        let m = if p == "/connect/token" { "POST" } else { "GET" };
        Mock::given(method(m))
            .and(path(p))
            .respond_with(ok(f))
            .mount(&server)
            .await;
    }
    for p in ["/v1/Clients", "/v1/Projects", "/v1/Activities"] {
        Mock::given(method("GET"))
            .and(path(p))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"value": []})))
            .mount(&server)
            .await;
    }
    Mock::given(method("GET"))
        .and(path(format!("/v1/People({PERSON})")))
        .respond_with(ok(person))
        .mount(&server)
        .await;
    let jibble =
        Jibble::new(Hosts::local(&server.uri()), &credentials("id", "secret")).with_breaks(true);
    (server, jibble)
}

fn at(h: u32, m: u32) -> jiff::Timestamp {
    format!("2026-11-02T{h:02}:{m:02}:00Z").parse().unwrap()
}

fn target(key: &str) -> SyncTarget {
    SyncTarget {
        project_id: Some("p-1".into()),
        activity_id: Some("a-1".into()),
        request_key: key.into(),
        ..SyncTarget::new(AccountId::new(), SyncMode::ClockInOut)
    }
}

fn work(start: jiff::Timestamp, end: Option<jiff::Timestamp>) -> TimeEntry {
    let mut e = TimeEntry::started(start);
    e.end = end;
    e.project = Some("Website".into());
    e.description = "spec".into();
    e
}

fn lunch(start: jiff::Timestamp, end: Option<jiff::Timestamp>) -> TimeEntry {
    let mut e = tt_core::breaks::entry("Lunch", start, start);
    e.end = end;
    e
}

async fn posted(server: &MockServer) -> Vec<Value> {
    server
        .received_requests()
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|r: &Request| r.method.as_str() == "POST" && r.url.path() == "/v1/TimeEntries")
        .map(|r| serde_json::from_slice(&r.body).unwrap())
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
}

#[tokio::test]
async fn break_types_come_from_the_persons_schedule() {
    let (_server, jibble) = setup("person_schedule.json").await;
    assert!(!jibble.capabilities().breaks, "no break types loaded yet");
    let types = jibble.catalog().await.unwrap().break_types;
    assert!(jibble.capabilities().breaks);
    let names: Vec<_> = types
        .iter()
        .map(|t| (t.name.as_str(), t.planned_minutes, t.paid))
        .collect();
    assert_eq!(
        names,
        [
            ("Lunch", Some(30), false),
            ("Coffee break", Some(15), false)
        ]
    );
}

#[tokio::test]
async fn no_schedule_means_no_breaks_and_breaks_off_by_default() {
    // A person without a schedule: no types, so no breaks (Jibble has no
    // untyped break: an `Out` without `breakId` is a clock-out).
    let (_server, jibble) = setup("person.json").await;
    assert_eq!(jibble.catalog().await.unwrap().break_types.len(), 0);
    assert!(!jibble.capabilities().breaks);
    assert_eq!(
        jibble.start(&lunch(at(10, 0), None), &target("op")).await,
        Err(ProviderError::Unsupported(
            "breaks without a schedule break"
        ))
    );
    // Unconfirmed shape: off unless enabled.
    let jibble = Jibble::new(
        Hosts::local("http://127.0.0.1:9"),
        &credentials("id", "secret"),
    );
    assert!(!jibble.capabilities().breaks);
}

#[tokio::test]
async fn take_and_end_break_are_switches() {
    let (server, jibble) = setup("person_schedule.json").await;
    accept_writes(&server).await;
    jibble.catalog().await.unwrap();
    let mut running = target("stop-a");
    running.remote = Some(RemoteRef::new("in-a"));
    // Take a break: one Out punch with the schedule's breakId.
    let (ra, rb) = jibble
        .switch(
            &work(at(9, 0), Some(at(12, 30))),
            &running,
            &lunch(at(12, 30), None),
            &target("start-lunch"),
        )
        .await
        .unwrap();
    assert_eq!(ra.get(NEXT_IN), Some(rb.key.as_str()));
    let mut break_target = target("stop-lunch");
    break_target.remote = Some(rb);
    // End the break: the previous task's In.
    jibble
        .switch(
            &lunch(at(12, 30), Some(at(13, 5))),
            &break_target,
            &work(at(13, 5), None),
            &target("start-b"),
        )
        .await
        .unwrap();
    let sent = posted(&server).await;
    assert_eq!(sent.len(), 2);
    assert_eq!(
        (&sent[0]["type"], &sent[0]["breakId"], &sent[0]["time"]),
        (
            &json!("Out"),
            &json!("b-lunch"),
            &json!("2026-11-02T12:30:00Z")
        )
    );
    assert!(sent[0].get("projectId").is_none(), "a break has no project");
    assert_eq!(
        (&sent[1]["type"], &sent[1]["projectId"]),
        (&json!("In"), &json!("p-1"))
    );
}

#[tokio::test]
async fn breaks_made_in_jibble_are_pulled_with_their_name() {
    let (server, jibble) = setup("person_schedule.json").await;
    Mock::given(method("GET"))
        .and(path("/v1/TimeEntries"))
        .respond_with(ok("punches_with_break.json"))
        .mount(&server)
        .await;
    for p in ["/v1/HourEntries", "/v1/PayPeriodSummary"] {
        Mock::given(method("GET"))
            .and(path(p))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"value": []})))
            .mount(&server)
            .await;
    }
    jibble.catalog().await.unwrap();
    let list = jibble
        .list(DateRange::new(at(0, 0), at(23, 0)))
        .await
        .unwrap();
    let rows: Vec<_> = list
        .iter()
        .map(|e| (e.remote.key.as_str(), e.kind.clone(), e.start, e.end))
        .collect();
    assert_eq!(
        rows,
        [
            ("in-a", EntryKind::Work, at(9, 0), Some(at(12, 30))),
            (
                "brk-1",
                EntryKind::Break {
                    break_type: Some("Lunch".into())
                },
                at(12, 30),
                Some(at(13, 5))
            ),
            ("in-b", EntryKind::Work, at(13, 5), Some(at(17, 0))),
        ]
    );
    assert_eq!(list[2].remote.get(OUT), Some("out-b"));
    // Without breaks on, the break still shows (untyped).
    let plain = Jibble::new(Hosts::local(&server.uri()), &credentials("id", "secret"));
    let list = plain
        .list(DateRange::new(at(0, 0), at(23, 0)))
        .await
        .unwrap();
    assert_eq!(list[1].kind, EntryKind::Break { break_type: None });
}

#[tokio::test]
async fn break_rule_rejection_shows_jibbles_message() {
    let (server, jibble) = setup("person_schedule.json").await;
    Mock::given(method("POST"))
        .and(path("/v1/TimeEntries"))
        .respond_with(
            ResponseTemplate::new(400).set_body_json(fixture("break_rule_rejection.json")),
        )
        .mount(&server)
        .await;
    jibble.catalog().await.unwrap();
    let err = jibble
        .start(&lunch(at(10, 0), None), &target("op"))
        .await
        .unwrap_err();
    assert_eq!(
        err,
        ProviderError::Rejected {
            status: 400,
            message: "Breaks can only be taken between 12:00 and 14:00.".into()
        }
    );
}

#[tokio::test]
async fn edit_break_patches_time_and_type() {
    let (server, jibble) = setup("person_schedule.json").await;
    accept_writes(&server).await;
    jibble.catalog().await.unwrap();
    let mut t = target("op");
    t.remote = Some(RemoteRef::new("brk-1").with(NEXT_IN, "in-b"));
    let before = lunch(at(12, 30), Some(at(13, 5)));
    let mut after = before.clone();
    after.kind = EntryKind::Break {
        break_type: Some("Coffee break".into()),
    };
    after.end = Some(at(12, 55));
    jibble.update(&before, &after, &t).await.unwrap();
    let patches: Vec<(String, Value)> = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .filter(|r| r.method.as_str() == "PATCH")
        .map(|r| {
            (
                r.url.path().to_owned(),
                serde_json::from_slice(&r.body).unwrap(),
            )
        })
        .collect();
    assert_eq!(
        patches,
        [
            (
                "/v1/TimeEntries(brk-1)".to_owned(),
                json!({"breakId": "b-coffee", "time": "2026-11-02T12:30:00Z"})
            ),
            (
                "/v1/TimeEntries(in-b)".to_owned(),
                json!({"time": "2026-11-02T12:55:00Z"})
            ),
        ]
    );
}
