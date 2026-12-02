//! Contract test against a live Kimai, normally the local Docker instance
//! (`dev/kimai/README.md`). Manual only:
//!
//! `cargo test -p tt-provider-kimai --test contract -- --ignored --nocapture`
//!
//! Needs `KIMAI_URL` and `KIMAI_API_TOKEN`. Writes (start, stop, edit, delete
//! of one entry dated 2001) only against `localhost`. Prints counts only,
//! never data or secrets.

use jiff::{SignedDuration, Timestamp};
use tt_core::model::{AccountId, SyncMode, SyncTarget, TimeEntry};
use tt_core::provider::{DateRange, Provider};
use tt_core::require_env;
use tt_provider_kimai::Kimai;
use tt_provider_kimai::provider::credentials;

#[tokio::test]
#[ignore = "live Kimai API"]
#[allow(clippy::too_many_lines)]
async fn contract() {
    let [url, token] = require_env!("KIMAI_URL", "KIMAI_API_TOKEN");
    let kimai = Kimai::new(&credentials(&url, &token));

    let identity = kimai.verify().await.expect("verify");
    assert!(!identity.person.is_empty(), "user name");
    println!("verify: ok ({} warnings)", identity.warnings.len());
    kimai.ping().await.expect("ping");
    println!("ping: ok");

    let catalog = kimai.catalog().await.expect("catalog");
    println!(
        "catalog: {} customers, {} projects, {} activities ({} global)",
        catalog.clients.len(),
        catalog.projects.len(),
        catalog.activities.len(),
        catalog
            .activities
            .iter()
            .filter(|a| a.project_id.is_none())
            .count()
    );
    for p in &catalog.projects {
        if let Some(c) = &p.client_id {
            assert!(
                catalog.clients.iter().any(|x| &x.id == c),
                "project customer listed"
            );
        }
    }

    let now = Timestamp::now();
    let entries = kimai
        .list(DateRange::new(
            now - SignedDuration::from_hours(14 * 24),
            now,
        ))
        .await
        .expect("list");
    println!("list: {} entries in 14 days", entries.len());

    let local = tt_provider_kimai::client::api_base(&url)
        .is_some_and(|u| matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")));
    if !local {
        println!("writes skipped: not a localhost server");
        return;
    }
    let active = catalog.active();
    let project = active.projects.first().expect("a visible project");
    let activity = active
        .activities
        .iter()
        .find(|a| a.project_id.is_none() || a.project_id.as_ref() == Some(&project.id))
        .expect("an activity for the project");
    let target = SyncTarget {
        project_id: Some(project.id.clone()),
        activity_id: Some(activity.id.clone()),
        ..SyncTarget::new(AccountId::new(), SyncMode::Timer)
    };

    // Start and stop, far in the past so nothing real is touched.
    let start: Timestamp = "2001-01-01T09:00:00Z".parse().unwrap();
    let mut entry = TimeEntry::started(start);
    entry.description = "Stint contract test".into();
    let remote = kimai.start(&entry, &target).await.expect("start");
    let target = SyncTarget {
        remote: Some(remote.clone()),
        ..target
    };
    entry.end = Some(start + SignedDuration::from_mins(90));
    kimai.stop(&entry, &target).await.expect("stop");
    let day = DateRange::new(start, start + SignedDuration::from_hours(24));
    let listed = kimai.list(day).await.expect("list after stop");
    let found = listed.iter().find(|e| e.remote == remote).expect("listed");
    assert_eq!(
        found.start, start,
        "same instant after the time-zone round trip"
    );
    assert_eq!(found.end, entry.end);
    assert!(kimai.matches_local(&entry, &target, found));
    println!("start/stop: ok");

    // Edit, then a retried create finds the existing timesheet.
    let before = entry.clone();
    entry.end = Some(start + SignedDuration::from_mins(120));
    kimai
        .update(&before, &entry, &target)
        .await
        .expect("update");
    let listed = kimai.list(day).await.expect("list after edit");
    let found = listed.iter().find(|e| e.remote == remote).expect("listed");
    assert_eq!(found.end, entry.end);
    let again = kimai
        .create(
            &entry,
            &SyncTarget {
                remote: None,
                ..target.clone()
            },
        )
        .await
        .expect("retried create");
    assert_eq!(again, remote, "no duplicate");
    println!("edit/retry: ok");

    kimai.delete(&entry, &target).await.expect("delete");
    kimai.delete(&entry, &target).await.expect("delete again");
    let listed = kimai.list(day).await.expect("list after delete");
    assert!(listed.iter().all(|e| e.remote != remote), "deleted");
    println!("delete: ok");
}
