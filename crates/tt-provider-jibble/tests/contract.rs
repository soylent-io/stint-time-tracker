//! Contract test against a live Jibble organization: read-only (verify, ping,
//! catalog, list). Manual or `workflow_dispatch` only:
//!
//! `cargo test -p tt-provider-jibble --test contract -- --ignored --nocapture`
//!
//! Needs `JIBBLE_CLIENT_ID` and `JIBBLE_CLIENT_SECRET`; `JIBBLE_ENV=test`
//! selects the test environment. Prints counts only, never data or secrets.

use jiff::{SignedDuration, Timestamp};
use tt_core::provider::{DateRange, Provider};
use tt_core::require_env;
use tt_provider_jibble::{Hosts, Jibble};

#[tokio::test]
#[ignore = "live Jibble API"]
async fn read_only_contract() {
    let [id, secret] = require_env!("JIBBLE_CLIENT_ID", "JIBBLE_CLIENT_SECRET");
    let env = tt_core::test_env::var("JIBBLE_ENV").unwrap_or_default();
    let creds = tt_provider_jibble::provider::credentials(&id, &secret);
    let jibble = Jibble::new(Hosts::for_env(&env), &creds);

    let identity = jibble.verify().await.expect("verify");
    assert!(!identity.organization.is_empty(), "organization name");
    println!("verify: ok ({} policy warnings)", identity.warnings.len());

    jibble.ping().await.expect("ping");
    println!("ping: ok");

    let catalog = jibble.catalog().await.expect("catalog");
    println!(
        "catalog: {} clients, {} projects, {} activities",
        catalog.clients.len(),
        catalog.projects.len(),
        catalog.activities.len()
    );
    for p in &catalog.projects {
        if let Some(c) = &p.client_id {
            assert!(
                catalog.clients.iter().any(|x| &x.id == c),
                "project client is in the client list"
            );
        }
    }

    let now = Timestamp::now();
    let entries = jibble
        .list(DateRange::new(
            now - SignedDuration::from_hours(14 * 24),
            now,
        ))
        .await
        .expect("list");
    for e in &entries {
        assert!(
            e.end.is_none_or(|end| end >= e.start),
            "entries end after they start"
        );
    }
    println!("list: {} entries in 14 days", entries.len());
}
