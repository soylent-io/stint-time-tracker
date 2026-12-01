//! Contract tests against a live solidtime, normally the local Docker instance
//! (`dev/solidtime/setup.sh`). Manual only:
//!
//! `cargo test -p tt-provider-solidtime --test contract -- --ignored --nocapture --test-threads=1`
//!
//! Needs `SOLIDTIME_URL` and `SOLIDTIME_API_TOKEN`; `SOLIDTIME_EMPLOYEE_API_TOKEN`
//! (optional) checks an Employee token too. Writes (start, stop, edit, delete
//! of one entry dated 2001) only against `localhost`. Prints counts only,
//! never data or secrets.

use jiff::{SignedDuration, Timestamp};
use tt_core::model::{AccountId, ORGANIZATION_KEY, SyncMode, SyncTarget, TimeEntry};
use tt_core::provider::{DateRange, Provider};
use tt_core::require_env;
use tt_provider_solidtime::Solidtime;
use tt_provider_solidtime::provider::credentials;

/// A provider for the token's first organization.
async fn connect(url: &str, token: &str) -> Solidtime {
    let identity = Solidtime::new(&credentials(url, token))
        .verify()
        .await
        .expect("verify");
    println!(
        "verify: ok ({} organizations, {} warnings)",
        identity.organizations.len(),
        identity.warnings.len()
    );
    let mut creds = credentials(url, token);
    creds.insert(
        ORGANIZATION_KEY.into(),
        identity.organizations[0].id.clone(),
    );
    Solidtime::new(&creds)
}

async fn read_only(p: &Solidtime) -> tt_core::model::Catalog {
    p.ping().await.expect("ping");
    let catalog = p.catalog().await.expect("catalog");
    println!(
        "catalog: {} clients, {} projects, {} tasks",
        catalog.clients.len(),
        catalog.projects.len(),
        catalog.activities.len()
    );
    let now = Timestamp::now();
    let entries = p
        .list(DateRange::new(
            now - SignedDuration::from_hours(14 * 24),
            now,
        ))
        .await
        .expect("list");
    println!("list: {} entries in 14 days", entries.len());
    catalog
}

/// Start, stop, edit and delete one entry far in the past.
async fn round_trip(p: &Solidtime, catalog: &tt_core::model::Catalog) {
    let start: Timestamp = "2001-01-01T09:00:00Z".parse().unwrap();
    let end = start + SignedDuration::from_mins(90);
    let range = DateRange::new(start, start + SignedDuration::from_hours(24));
    let task = catalog.active().activities.into_iter().next();
    let mut target = SyncTarget {
        project_id: task.as_ref().and_then(|t| t.project_id.clone()),
        activity_id: task.map(|t| t.id),
        ..SyncTarget::new(AccountId::new(), SyncMode::Timer)
    };
    let mut entry = TimeEntry::started(start);
    entry.description = "Stint contract test".into();

    let remote = p.start(&entry, &target).await.expect("start");
    // Retrying a start whose answer was lost adopts the same timer.
    assert_eq!(p.start(&entry, &target).await.expect("start retry"), remote);
    target.remote = Some(remote.clone());
    entry.end = Some(end);
    p.stop(&entry, &target).await.expect("stop");

    let listed = p.list(range).await.expect("list");
    let found = listed.iter().find(|e| e.remote == remote).expect("listed");
    assert_eq!((found.start, found.end), (start, Some(end)));
    assert!(p.matches_local(&entry, &target, found));

    let mut edited = entry.clone();
    edited.start = start + SignedDuration::from_mins(15);
    edited.description = "Stint contract test (edited)".into();
    p.update(&entry, &edited, &target).await.expect("update");
    let listed = p.list(range).await.expect("list");
    let found = listed.iter().find(|e| e.remote == remote).expect("listed");
    assert!(p.matches_local(&edited, &target, found));

    // A completed entry with the same times is not created twice.
    p.delete(&edited, &target).await.expect("delete");
    let mut done = edited.clone();
    done.targets.clear();
    target.remote = None;
    let created = p.create(&done, &target).await.expect("create");
    assert_eq!(
        p.create(&done, &target).await.expect("create retry"),
        created
    );
    target.remote = Some(created);
    p.delete(&done, &target).await.expect("delete");
    p.delete(&done, &target).await.expect("delete again");
    assert!(
        !p.list(range)
            .await
            .expect("list")
            .iter()
            .any(|e| Some(&e.remote) == target.remote.as_ref())
    );
    println!("round trip: ok");
}

fn is_local(url: &str) -> bool {
    tt_provider_solidtime::client::api_base(url)
        .and_then(|u| u.host_str().map(str::to_owned))
        .is_some_and(|h| h == "localhost" || h == "127.0.0.1")
}

async fn run(url: &str, token: &str) {
    let p = connect(url, token).await;
    let catalog = read_only(&p).await;
    if is_local(url) {
        round_trip(&p, &catalog).await;
    } else {
        println!("round trip: skipped (not localhost)");
    }
}

#[tokio::test]
#[ignore = "live solidtime API"]
async fn owner_token_contract() {
    let [url, token] = require_env!("SOLIDTIME_URL", "SOLIDTIME_API_TOKEN");
    run(&url, &token).await;
}

#[tokio::test]
#[ignore = "live solidtime API"]
async fn employee_token_contract() {
    let [url, token] = require_env!("SOLIDTIME_URL", "SOLIDTIME_EMPLOYEE_API_TOKEN");
    run(&url, &token).await;
}
