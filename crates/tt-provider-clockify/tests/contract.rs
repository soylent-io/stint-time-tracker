//! Contract tests against a live Clockify workspace. Manual only:
//!
//! `cargo test -p tt-provider-clockify --test contract -- --ignored --nocapture --test-threads=1`
//!
//! Needs `CLOCKIFY_API_KEY`; `CLOCKIFY_WORKSPACE_ID` picks the workspace (default:
//! the key's first). `read_only_contract` needs about 10 requests;
//! `round_trip_contract` writes one entry dated 2001 and deletes it (about 12
//! more). The free plan allows 30 requests per hour per workspace. Prints
//! counts only, never data or secrets.

use jiff::{SignedDuration, Timestamp};
use tt_core::model::{AccountId, ORGANIZATION_KEY, SyncMode, SyncTarget, TimeEntry};
use tt_core::provider::{DateRange, Provider};
use tt_core::require_env;
use tt_provider_clockify::provider::{credentials, parse_workspace};
use tt_provider_clockify::{Clockify, Hosts};

/// A provider for the workspace from `CLOCKIFY_WORKSPACE_ID` (or the first).
async fn connect(key: &str) -> Clockify {
    let identity = Clockify::new(Hosts::clockify(), &credentials(key))
        .verify()
        .await
        .expect("verify");
    println!("verify: ok ({} workspaces)", identity.organizations.len());
    let wanted = tt_core::test_env::var("CLOCKIFY_WORKSPACE_ID").unwrap_or_default();
    let choice = identity
        .organizations
        .iter()
        .find(|o| !wanted.is_empty() && parse_workspace(&o.id).1 == wanted)
        .or(identity.organizations.first())
        .expect("a workspace");
    println!("region: {}", parse_workspace(&choice.id).0);
    let mut creds = credentials(key);
    creds.insert(ORGANIZATION_KEY.into(), choice.id.clone());
    let p = Clockify::new(Hosts::clockify(), &creds);
    p.verify().await.expect("verify with workspace");
    p
}

async fn read_only(p: &Clockify) {
    p.ping().await.expect("ping");
    let catalog = p.catalog().await.expect("catalog");
    println!(
        "catalog: {} clients, {} projects, {} tasks; required: {:?}",
        catalog.clients.len(),
        catalog.projects.len(),
        catalog.activities.len(),
        p.capabilities().required_fields
    );
    for project in &catalog.projects {
        if let Some(c) = &project.client_id {
            assert!(
                catalog.clients.iter().any(|x| &x.id == c),
                "project client is in the client list"
            );
        }
    }
    let now = Timestamp::now();
    let entries = p
        .list(DateRange::new(
            now - SignedDuration::from_hours(14 * 24),
            now,
        ))
        .await
        .expect("list");
    println!("list: {} entries in 14 days", entries.len());
}

#[tokio::test]
#[ignore = "live Clockify API"]
async fn read_only_contract() {
    let [key] = require_env!("CLOCKIFY_API_KEY");
    read_only(&connect(&key).await).await;
}

/// Start (backdated), stop, edit and delete one entry far in the past.
#[tokio::test]
#[ignore = "live Clockify API (writes)"]
async fn round_trip_contract() {
    let [key] = require_env!("CLOCKIFY_API_KEY");
    let p = connect(&key).await;
    let catalog = p.catalog().await.expect("catalog");
    let start: Timestamp = "2001-01-01T09:00:00Z".parse().unwrap();
    let end = start + SignedDuration::from_mins(90);
    let range = DateRange::new(start, start + SignedDuration::from_hours(24));
    let task = catalog.active().activities.into_iter().next();
    let mut target = SyncTarget {
        project_id: task
            .as_ref()
            .and_then(|t| t.project_id.clone())
            .or_else(|| catalog.active().projects.first().map(|p| p.id.clone())),
        activity_id: task.map(|t| t.id),
        ..SyncTarget::new(AccountId::new(), SyncMode::Timer)
    };
    let mut entry = TimeEntry::started(start);
    entry.description = "Stint contract test".into();

    let remote = p.start(&entry, &target).await.expect("start");
    target.remote = Some(remote.clone());
    entry.end = Some(end);
    p.stop(&entry, &target).await.expect("stop");

    let listed = p.list(range).await.expect("list");
    let found = listed
        .iter()
        .find(|e| e.remote.key == remote.key)
        .expect("listed");
    assert_eq!((found.start, found.end), (start, Some(end)));
    assert!(p.matches_local(&entry, &target, found));

    let mut edited = entry.clone();
    edited.end = Some(end + SignedDuration::from_mins(30));
    edited.description = "Stint contract test (edited)".into();
    p.update(&entry, &edited, &target).await.expect("update");
    let listed = p.list(range).await.expect("list");
    let found = listed
        .iter()
        .find(|e| e.remote.key == remote.key)
        .expect("listed");
    assert!(p.matches_local(&edited, &target, found));

    p.delete(&edited, &target).await.expect("delete");
    p.delete(&edited, &target).await.expect("delete again");
    assert!(
        !p.list(range)
            .await
            .expect("list")
            .iter()
            .any(|e| e.remote.key == remote.key)
    );
    println!("round trip: ok");
}
