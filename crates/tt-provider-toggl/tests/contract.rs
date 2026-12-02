//! Contract tests against the live Toggl 2.0 API. Manual only:
//!
//! `cargo test -p tt-provider-toggl --test contract -- --ignored --nocapture --test-threads=1`
//!
//! Needs `TOGGL_API_TOKEN` (an API key). The round trip (start, stop, edit,
//! delete of one entry two days ago) runs only with `TOGGL_WORKSPACE_ID`, a
//! workspace meant for tests; starting it stops a timer running in Toggl.
//! About 15 requests of the hourly quota. Prints counts only, never data or
//! secrets.

use jiff::{SignedDuration, Timestamp};
use tt_core::model::{AccountId, Catalog, ORGANIZATION_KEY, SyncMode, SyncTarget, TimeEntry};
use tt_core::provider::{DateRange, Provider};
use tt_core::require_env;
use tt_provider_toggl::Toggl;
use tt_provider_toggl::provider::credentials;

/// A provider for workspace id `workspace`, else the key's first workspace.
async fn connect(token: &str, workspace: Option<&str>) -> Toggl {
    let identity = Toggl::new(&credentials(token))
        .verify()
        .await
        .expect("verify");
    println!("verify: ok ({} workspaces)", identity.organizations.len());
    let choice = identity
        .organizations
        .iter()
        .find(|o| workspace.is_none_or(|ws| o.id.ends_with(&format!(":{ws}"))))
        .expect("TOGGL_WORKSPACE_ID is one of the key's workspaces");
    let mut creds = credentials(token);
    creds.insert(ORGANIZATION_KEY.into(), choice.id.clone());
    let p = Toggl::new(&creds);
    p.verify().await.expect("verify the chosen workspace");
    p
}

async fn read_only(p: &Toggl) -> Catalog {
    p.ping().await.expect("ping");
    let catalog = p.catalog().await.expect("catalog");
    println!(
        "catalog: {} clients, {} projects, {} tasks (activities {})",
        catalog.clients.len(),
        catalog.projects.len(),
        catalog.activities.len(),
        p.capabilities().activities
    );
    let now = Timestamp::now();
    let entries = p
        .list(DateRange::new(
            now - SignedDuration::from_hours(7 * 24),
            now,
        ))
        .await
        .expect("list");
    println!("list: {} entries in 7 days", entries.len());
    catalog
}

/// Start, stop, edit and delete one entry two days ago.
async fn round_trip(p: &Toggl, catalog: &Catalog) {
    let day = Timestamp::now() - SignedDuration::from_hours(48);
    let start = Timestamp::from_second(day.as_second() - day.as_second() % 3600).unwrap();
    let end = start + SignedDuration::from_mins(90);
    let range = DateRange::new(start, start + SignedDuration::from_hours(24));
    let project = catalog.active().projects.into_iter().next();
    let mut target = SyncTarget {
        project_id: project.map(|p| p.id),
        request_key: "contract".into(),
        ..SyncTarget::new(AccountId::new(), SyncMode::Timer)
    };
    let mut entry = TimeEntry::started(start);
    entry.description = "Stint contract test".into();

    let remote = p.start(&entry, &target).await.expect("start");
    target.remote = Some(remote.clone());
    let listed = p.list(range).await.expect("list");
    let found = listed
        .iter()
        .find(|e| e.remote == remote)
        .expect("listed running");
    assert_eq!((found.start, found.end), (start, None), "running");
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

    p.delete(&edited, &target).await.expect("delete");
    p.delete(&edited, &target).await.expect("delete again");
    assert!(
        !p.list(range)
            .await
            .expect("list")
            .iter()
            .any(|e| e.remote == remote && !e.deleted)
    );
    println!("round trip: ok");
}

#[tokio::test]
#[ignore = "live Toggl API"]
async fn token_contract() {
    let [token] = require_env!("TOGGL_API_TOKEN");
    let workspace = tt_core::test_env::var("TOGGL_WORKSPACE_ID");
    let p = connect(&token, workspace.as_deref()).await;
    let catalog = read_only(&p).await;
    if workspace.is_some() {
        round_trip(&p, &catalog).await;
    } else {
        println!("round trip: skipped (TOGGL_WORKSPACE_ID not set)");
    }
}
