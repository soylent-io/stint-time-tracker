use jiff::SignedDuration;

use super::*;
use crate::model::{Identity, RemoteRef};

pub(crate) fn at(h: u32, m: u32) -> Timestamp {
    let day: Timestamp = "2026-11-02T00:00:00Z".parse().unwrap();
    day + SignedDuration::from_mins(i64::from(h * 60 + m))
}

/// JSON written by the chrono-based version (queue payloads): `Z` suffix,
/// 0, 3, 6 or 9 fractional digits.
pub(crate) const CHRONO_ENTRY_JSON: &str = r#"{"id":"7f1c2a9e-4b1d-4c39-9a51-2f0c8e6d3b10","kind":"Work","start":"2026-11-02T09:00:00Z","end":"2026-11-02T10:30:00.123Z","client":null,"project":"Website","activity":null,"description":"","updated_at":"2026-11-02T10:30:00.123456789Z","deleted":false,"targets":[]}"#;

/// The whole test day.
pub(crate) fn day() -> DateRange {
    DateRange::new(at(0, 0), at(23, 59))
}

pub(crate) fn account(name: &str) -> Account {
    Account {
        id: AccountId::new(),
        kind: ProviderKind::new("fake"),
        display_name: name.into(),
        identity: Identity {
            person: "Ada".into(),
            organization: "Org".into(),
            ..Identity::default()
        },
        default_sync_mode: SyncMode::Timer,
        needs_attention: None,
        created_at: at(8, 0),
    }
}

pub(crate) fn finished(start: Timestamp, end: Timestamp) -> TimeEntry {
    let mut e = TimeEntry::started(start);
    e.end = Some(end);
    e
}

#[test]
fn fresh_database_reaches_latest_version() {
    let store = Store::open_in_memory().unwrap();
    assert_eq!(store.schema_version().unwrap(), LATEST_VERSION);
}

#[test]
fn every_earlier_version_migrates_to_latest() {
    for start in 0..LATEST_VERSION {
        let conn = Connection::open_in_memory().unwrap();
        migrate::migrate_to(&conn, start).unwrap();
        assert_eq!(migrate::version(&conn).unwrap(), start);
        let store = Store::init(conn).unwrap();
        assert_eq!(
            store.schema_version().unwrap(),
            LATEST_VERSION,
            "from {start}"
        );
    }
}

#[test]
fn queue_rows_from_version_1_read_as_outcome_known() {
    let conn = Connection::open_in_memory().unwrap();
    migrate::migrate_to(&conn, 1).unwrap();
    let (entry, acc) = (EntryId::new(), AccountId::new());
    // A bare queue row: its entry and account do not matter here.
    conn.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
    conn.execute(
        "INSERT INTO sync_queue (entry_id, account_id, op) VALUES (?1, ?2, 'create')",
        [entry.to_string(), acc.to_string()],
    )
    .unwrap();
    let store = Store::init(conn).unwrap();
    let item = store.queue_item(1).unwrap().unwrap();
    assert_eq!((item.entry_id, item.op), (entry, Op::Create));
    assert!(!item.outcome_unknown);
}

#[test]
fn reopening_file_keeps_data() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data").join("stint.db");
    let entry = finished(at(9, 0), at(10, 0));
    {
        let store = Store::open(&path).unwrap();
        store.save_entry(&entry).unwrap();
    }
    let store = Store::open(&path).unwrap();
    assert_eq!(store.entry(entry.id).unwrap(), Some(entry));
}

/// An update restarts the app while an entry runs.
#[test]
fn running_entry_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stint.db");
    let entry = TimeEntry::started(at(9, 0));
    Store::open(&path).unwrap().save_entry(&entry).unwrap();
    let store = Store::open(&path).unwrap();
    let running = store.running_entry().unwrap().unwrap();
    assert_eq!((running.id, running.start), (entry.id, at(9, 0)));
    assert_eq!(running.end, None);
}

#[test]
fn newer_schema_is_refused_and_file_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stint.db");
    {
        let store = Store::open(&path).unwrap();
        store
            .conn
            .execute(
                "INSERT INTO schema_version (version) VALUES (?1)",
                [LATEST_VERSION + 1],
            )
            .unwrap();
        // Fold the WAL into the main file so the bytes below are complete.
        store
            .conn
            .pragma_update(None, "journal_mode", "DELETE")
            .unwrap();
    }
    let before = std::fs::read(&path).unwrap();
    let Err(error) = Store::open(&path) else {
        panic!("newer schema must be refused");
    };
    assert!(matches!(
        error,
        StoreError::NewerSchema { found, supported } if found == LATEST_VERSION + 1 && supported == LATEST_VERSION
    ));
    assert!(error.to_string().contains("newer version"));
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn accounts_crud_and_current() {
    let store = Store::open_in_memory().unwrap();
    let a = account("A");
    let mut b = account("B");
    b.created_at = at(9, 0);
    store.insert_account(&a).unwrap();
    store.insert_account(&b).unwrap();
    assert_eq!(store.accounts().unwrap(), [a.clone(), b.clone()]);
    assert_eq!(store.current_account().unwrap(), None);

    store.set_current_account(Some(b.id)).unwrap();
    assert_eq!(store.current_account().unwrap(), Some(b.id));
    store.set_current_account(Some(a.id)).unwrap();
    assert_eq!(store.current_account().unwrap(), Some(a.id));
    store.set_current_account(None).unwrap();
    assert_eq!(store.current_account().unwrap(), None);

    store.set_needs_attention(a.id, Some("revoked")).unwrap();
    store
        .set_default_sync_mode(a.id, SyncMode::HourEntry)
        .unwrap();
    let loaded = store.account(a.id).unwrap().unwrap();
    assert_eq!(loaded.needs_attention.as_deref(), Some("revoked"));
    assert_eq!(loaded.default_sync_mode, SyncMode::HourEntry);
}

#[test]
fn catalog_round_trips_per_account() {
    let store = Store::open_in_memory().unwrap();
    let a = AccountId::new();
    let catalog = Catalog {
        clients: vec![Client {
            id: "c1".into(),
            name: "Acme".into(),
            archived: false,
            color: Rgb::parse("#8BC34A"),
        }],
        projects: vec![Project {
            id: "p1".into(),
            name: "Web".into(),
            client_id: Some("c1".into()),
            archived: true,
            color: Rgb::parse("#ef5350"),
        }],
        activities: vec![Activity {
            id: "a1".into(),
            name: "Dev".into(),
            project_id: None,
            archived: false,
        }],
        break_types: vec![BreakType {
            id: "b1".into(),
            name: "Lunch".into(),
            planned_minutes: Some(30),
            paid: false,
        }],
    };
    store.replace_catalog(a, &catalog).unwrap();
    assert_eq!(store.catalog(a).unwrap(), catalog);
    // Unreadable stored color: no color, the catalog still loads.
    store
        .conn
        .execute("UPDATE projects SET color = 'teal'", [])
        .unwrap();
    assert_eq!(store.catalog(a).unwrap().projects[0].color, None);
    assert_eq!(store.catalog(AccountId::new()).unwrap(), Catalog::default());
    store.replace_catalog(a, &Catalog::default()).unwrap();
    assert_eq!(store.catalog(a).unwrap(), Catalog::default());
}

#[test]
fn entries_crud_with_targets() {
    let store = Store::open_in_memory().unwrap();
    let acc = account("A");
    store.insert_account(&acc).unwrap();
    let mut entry = finished(at(9, 0), at(10, 0));
    entry.project = Some("Web".into());
    let mut target = SyncTarget::new(acc.id, SyncMode::ClockInOut);
    target.remote = Some(RemoteRef::new("in-1").with("out", "out-1"));
    target.project_id = Some("p1".into());
    target.state = SyncState::Failed {
        error: "locked".into(),
    };
    entry.targets.push(target);
    store.save_entry(&entry).unwrap();
    assert_eq!(store.entry(entry.id).unwrap().as_ref(), Some(&entry));
    assert_eq!(
        store.entry_by_remote(acc.id, "in-1").unwrap().map(|e| e.id),
        Some(entry.id)
    );
    assert_eq!(store.entry_by_remote(acc.id, "out-1").unwrap(), None);

    entry.description = "changed".into();
    entry.targets[0].state = SyncState::Synced;
    store.save_entry(&entry).unwrap();
    assert_eq!(store.entry(entry.id).unwrap().as_ref(), Some(&entry));

    store.purge_entry(entry.id).unwrap();
    assert_eq!(store.entry(entry.id).unwrap(), None);
}

#[test]
fn range_query_orders_by_end_and_skips_deleted() {
    let store = Store::open_in_memory().unwrap();
    let early = finished(at(8, 0), at(9, 0));
    let late = finished(at(9, 0), at(11, 0));
    let mut gone = finished(at(9, 30), at(10, 0));
    gone.deleted = true;
    let running = TimeEntry::started(at(11, 0));
    let outside = finished(at(1, 0), at(2, 0));
    for e in [&early, &late, &gone, &running, &outside] {
        store.save_entry(e).unwrap();
    }
    let range = DateRange::new(at(7, 0), at(23, 0));
    let ids: Vec<_> = store
        .entries_in(range)
        .unwrap()
        .into_iter()
        .map(|e| e.id)
        .collect();
    assert_eq!(ids, [running.id, late.id, early.id]);
    assert_eq!(
        store.running_entry().unwrap().map(|e| e.id),
        Some(running.id)
    );
    assert_eq!(store.all_entries().unwrap().len(), 5);
}

#[test]
fn queue_keeps_order_and_states() {
    let store = Store::open_in_memory().unwrap();
    let acc = account("A");
    store.insert_account(&acc).unwrap();
    let entry = TimeEntry::started(at(9, 0));
    store.save_entry(&entry).unwrap();
    let start = store.enqueue(entry.id, acc.id, Op::Start, None).unwrap();
    let stop = store.enqueue(entry.id, acc.id, Op::Stop, None).unwrap();
    let update = store
        .enqueue(entry.id, acc.id, Op::Update, Some(&entry))
        .unwrap();
    let queue = store.queue(acc.id).unwrap();
    assert_eq!(
        queue.iter().map(|q| q.op).collect::<Vec<_>>(),
        [Op::Start, Op::Stop, Op::Update]
    );
    assert_eq!(queue[2].before.as_ref(), Some(&entry));
    assert_eq!(store.pending_count(acc.id).unwrap(), 3);
    assert!(store.has_ops(entry.id, acc.id).unwrap());

    store
        .defer_queue_item(start, 2, at(9, 5), "timeout", false)
        .unwrap();
    store.fail_queue_item(stop, "rejected").unwrap();
    let queue = store.queue(acc.id).unwrap();
    assert_eq!((queue[0].attempts, queue[0].next_attempt_at), (2, at(9, 5)));
    assert!(queue[1].failed);

    store.make_due(acc.id).unwrap();
    assert_eq!(store.queue(acc.id).unwrap()[0].next_attempt_at, from_ms(0));
    store.retry_entry(entry.id, acc.id).unwrap();
    assert!(!store.queue(acc.id).unwrap()[1].failed);

    assert!(!store.queue(acc.id).unwrap()[0].outcome_unknown);
    store
        .defer_queue_item(start, 3, at(9, 6), "timeout", true)
        .unwrap();
    store
        .defer_queue_item(start, 4, at(9, 7), "rate limited", false)
        .unwrap();
    store.retry_entry(entry.id, acc.id).unwrap();
    let queue = store.queue(acc.id).unwrap();
    assert!(queue[0].outcome_unknown, "kept across retries");
    assert!(!queue[1].outcome_unknown);

    store.remove_queue_item(update).unwrap();
    assert_eq!(store.pending_count(acc.id).unwrap(), 2);
    store.drop_ops(entry.id, acc.id).unwrap();
    assert_eq!(store.pending_count(acc.id).unwrap(), 0);
}

#[test]
fn deleting_account_keeps_entries_and_drops_its_data() {
    let store = Store::open_in_memory().unwrap();
    let a = account("A");
    let b = account("B");
    store.insert_account(&a).unwrap();
    store.insert_account(&b).unwrap();
    store
        .replace_catalog(
            a.id,
            &Catalog {
                clients: vec![Client {
                    id: "c".into(),
                    name: "C".into(),
                    archived: false,
                    color: None,
                }],
                ..Catalog::default()
            },
        )
        .unwrap();
    let mut kept = finished(at(9, 0), at(10, 0));
    kept.targets.push(SyncTarget::new(a.id, SyncMode::Timer));
    kept.targets.push(SyncTarget::new(b.id, SyncMode::Timer));
    let mut tombstone = finished(at(10, 0), at(11, 0));
    tombstone.deleted = true;
    tombstone
        .targets
        .push(SyncTarget::new(a.id, SyncMode::Timer));
    store.save_entry(&kept).unwrap();
    store.save_entry(&tombstone).unwrap();
    store
        .enqueue(kept.id, a.id, Op::Update, Some(&kept))
        .unwrap();

    store.delete_account(a.id).unwrap();

    assert_eq!(store.account(a.id).unwrap(), None);
    assert_eq!(store.catalog(a.id).unwrap(), Catalog::default());
    assert_eq!(store.pending_count(a.id).unwrap(), 0);
    let kept = store.entry(kept.id).unwrap().unwrap();
    assert_eq!(kept.targets.len(), 1);
    assert_eq!(kept.targets[0].account_id, b.id);
    assert_eq!(store.entry(tombstone.id).unwrap(), None);
}

#[test]
fn tx_rolls_back_on_error() {
    let store = Store::open_in_memory().unwrap();
    let entry = finished(at(9, 0), at(10, 0));
    let result: Result<()> = store.tx(|s| {
        s.save_entry(&entry)?;
        Err(StoreError::Corrupt("boom".into()))
    });
    assert!(result.is_err());
    assert_eq!(store.entry(entry.id).unwrap(), None);
}

#[test]
fn reads_rows_written_by_chrono_version() {
    let store = Store::open_in_memory().unwrap();
    let acc = account("A");
    store.insert_account(&acc).unwrap();
    let entry = TimeEntry::started(at(9, 0));
    store.save_entry(&entry).unwrap();
    // 2026-11-02T09:00:00.123Z as written by `DateTime<Utc>::timestamp_millis`.
    store
        .conn
        .execute(
            "INSERT INTO sync_queue (entry_id, account_id, op, payload, next_attempt_ms) VALUES (?1, ?2, 'update', ?3, 1793610000123)",
            params![
                entry.id.to_string(),
                acc.id.to_string(),
                CHRONO_ENTRY_JSON
            ],
        )
        .unwrap();
    // The payload's own id need not match `entry_id` for this check.
    let item = &store.queue(acc.id).unwrap()[0];
    assert_eq!(
        item.next_attempt_at,
        at(9, 0) + SignedDuration::from_millis(123)
    );
    assert_eq!(item.before.as_ref().unwrap().start, at(9, 0));
}

#[test]
fn timestamps_keep_millisecond_precision() {
    let store = Store::open_in_memory().unwrap();
    let start = at(9, 0) + SignedDuration::from_millis(123);
    let entry = finished(start, start + SignedDuration::from_mins(5));
    store.save_entry(&entry).unwrap();
    assert_eq!(store.entry(entry.id).unwrap().unwrap().start, start);
}

#[test]
fn recent_names_and_last_end() {
    let store = Store::open_in_memory().unwrap();
    assert_eq!(store.last_end().unwrap(), None);
    for (h, project) in [(8, "Old"), (9, "Website"), (10, "Old"), (11, "Docs")] {
        let mut e = finished(at(h, 0), at(h, 30));
        e.project = Some(project.into());
        store.save_entry(&e).unwrap();
    }
    let mut gone = finished(at(12, 0), at(12, 30));
    gone.project = Some("Deleted".into());
    gone.deleted = true;
    store.save_entry(&gone).unwrap();
    store.save_entry(&TimeEntry::started(at(13, 0))).unwrap();
    assert_eq!(
        store.recent_names(NameKind::Project, 5).unwrap(),
        ["Docs", "Old", "Website"]
    );
    assert_eq!(store.recent_names(NameKind::Project, 1).unwrap(), ["Docs"]);
    assert_eq!(
        store.recent_names(NameKind::Client, 5).unwrap(),
        Vec::<String>::new()
    );
    assert_eq!(store.last_end().unwrap(), Some(at(11, 30)));
}

#[test]
fn recent_projects_are_distinct_combinations_newest_first() {
    let store = Store::open_in_memory().unwrap();
    let combo = |c: Option<&str>, p: Option<&str>, a: Option<&str>| RecentProject {
        client: c.map(Into::into),
        project: p.map(Into::into),
        activity: a.map(Into::into),
    };
    let seeded = [
        combo(Some("Acme"), Some("Website"), None),
        combo(None, Some("Docs"), Some("Writing")),
        combo(Some("Acme"), Some("Website"), None), // duplicate, newer
        combo(Some("Acme"), Some("Website"), Some("Dev")),
        combo(None, None, None), // no names: not a project
        combo(Some("Globex"), Some("Shop"), None),
        combo(None, None, Some("Meeting")),
        combo(Some("Initech"), Some("TPS"), None),
    ];
    for (h, c) in (1..).zip(&seeded) {
        let mut e = finished(at(h, 0), at(h, 30));
        e.client.clone_from(&c.client);
        e.project.clone_from(&c.project);
        e.activity.clone_from(&c.activity);
        store.save_entry(&e).unwrap();
    }
    let mut gone = finished(at(20, 0), at(20, 30));
    gone.project = Some("Deleted".into());
    gone.deleted = true;
    store.save_entry(&gone).unwrap();

    assert_eq!(
        store.recent_projects(5).unwrap(),
        [
            seeded[7].clone(),
            seeded[6].clone(),
            seeded[5].clone(),
            seeded[3].clone(),
            seeded[2].clone(),
        ]
    );
    assert_eq!(store.recent_projects(10).unwrap().len(), 6);
    assert_eq!(
        seeded[0].start_request(),
        crate::timer::StartRequest {
            client: Some("Acme".into()),
            project: Some("Website".into()),
            ..Default::default()
        }
    );
}

#[test]
fn failed_entries_counts_entries_not_operations() {
    let store = Store::open_in_memory().unwrap();
    let (a, b) = (account("A"), account("B"));
    store.insert_account(&a).unwrap();
    store.insert_account(&b).unwrap();
    let entry = TimeEntry::started(at(9, 0));
    store.save_entry(&entry).unwrap();
    assert_eq!(store.failed_entries(a.id).unwrap(), 0);
    let start = store.enqueue(entry.id, a.id, Op::Start, None).unwrap();
    let stop = store.enqueue(entry.id, a.id, Op::Stop, None).unwrap();
    store.enqueue(entry.id, b.id, Op::Start, None).unwrap();
    store.fail_queue_item(start, "rejected").unwrap();
    store.fail_queue_item(stop, "rejected").unwrap();
    assert_eq!(store.failed_entries(a.id).unwrap(), 1);
    assert_eq!(store.failed_entries(b.id).unwrap(), 0, "other account");
}

#[test]
fn history_lists_finished_entries_newest_end_first() {
    let store = Store::open_in_memory().unwrap();
    let a = finished(at(9, 0), at(11, 0));
    let b = finished(at(13, 0), at(15, 0));
    let long = finished(at(8, 0), at(16, 0));
    let old = finished(at(6, 0), at(7, 0));
    let mut gone = finished(at(10, 0), at(12, 0));
    gone.deleted = true;
    for e in [&a, &b, &long, &old, &gone] {
        store.save_entry(e).unwrap();
    }
    store.save_entry(&TimeEntry::started(at(17, 0))).unwrap();
    let ids: Vec<_> = store
        .history(at(8, 0))
        .unwrap()
        .into_iter()
        .map(|e| e.id)
        .collect();
    assert_eq!(
        ids,
        [long.id, b.id, a.id],
        "running, deleted and older ends left out"
    );
}

#[test]
fn entries_counted_by_client_and_project() {
    let store = Store::open_in_memory().unwrap();
    for (h, client, project, deleted) in [
        (8, Some("Acme"), Some("Website"), false),
        (9, Some("Acme"), Some("Shop"), false),
        (10, Some("Acme"), Some("Website"), true),
        (11, None, Some("Website"), false),
    ] {
        let mut e = finished(at(h, 0), at(h, 30));
        e.client = client.map(Into::into);
        e.project = project.map(Into::into);
        e.deleted = deleted;
        store.save_entry(&e).unwrap();
    }
    assert_eq!(store.count_entries(Some("Acme"), None).unwrap(), 2);
    assert_eq!(
        store.count_entries(Some("Acme"), Some("Website")).unwrap(),
        1
    );
    assert_eq!(store.count_entries(None, Some("Website")).unwrap(), 1);
    assert_eq!(store.count_entries(Some("Globex"), None).unwrap(), 0);
}
