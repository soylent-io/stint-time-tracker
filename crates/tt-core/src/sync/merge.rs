//! Pull and merge: reconciling the current provider's entries with local data.
//!
//! Local data is authoritative. Remote entries unknown locally are imported.
//! For known entries, any remote difference or deletion queues an `update` or
//! `create` that restores the local version, except foreign changes (someone
//! else's edit, approved/locked periods): those replace local data, pending
//! local operations for that entry are dropped and other providers become
//! outdated / pending delete.

use std::collections::HashSet;

use jiff::Timestamp;

use super::local;
use crate::model::{AccountId, Catalog, SyncState, SyncTarget, TimeEntry};
use crate::provider::{DateRange, Provider, RemoteEntry};
use crate::store::{Op, Store, StoreError};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct MergeReport {
    pub imported: usize,
    /// Remote changes or deletions queued to be overwritten with local data.
    pub restored: usize,
    /// Foreign changes taken into local data.
    pub taken: usize,
}

/// Names for the remote ids, from the account's cached catalog.
fn names(catalog: &Catalog, r: &RemoteEntry) -> (Option<String>, Option<String>, Option<String>) {
    let project = r.project_id.as_deref().and_then(|id| catalog.project(id));
    let client_id = r
        .client_id
        .clone()
        .or_else(|| project.and_then(|p| p.client_id.clone()));
    (
        client_id
            .as_deref()
            .and_then(|id| catalog.client_name(id))
            .map(str::to_owned),
        project.map(|p| p.name.clone()),
        r.activity_id
            .as_deref()
            .and_then(|id| catalog.activity_name(id))
            .map(str::to_owned),
    )
}

/// Local entry fields replaced by the remote version.
fn take_remote(
    entry: &mut TimeEntry,
    account: AccountId,
    catalog: &Catalog,
    r: &RemoteEntry,
    now: Timestamp,
) {
    let (client, project, activity) = names(catalog, r);
    entry.kind = r.kind.clone();
    entry.start = r.start;
    entry.end = r.end;
    entry.client = client;
    entry.project = project;
    entry.activity = activity;
    entry.description.clone_from(&r.description);
    entry.updated_at = now;
    if let Some(t) = entry.target_mut(account) {
        t.remote = Some(r.remote.clone());
        t.sync_mode = r.sync_mode;
        t.client_id.clone_from(&r.client_id);
        t.project_id.clone_from(&r.project_id);
        t.activity_id.clone_from(&r.activity_id);
        t.state = SyncState::Synced;
    }
    local::mark_others_outdated(entry, Some(account));
}

/// The entry as the provider has it (the `before` of a restoring update).
fn as_remote(entry: &TimeEntry, account: AccountId, r: &RemoteEntry) -> TimeEntry {
    let mut before = entry.clone();
    before.kind = r.kind.clone();
    before.start = r.start;
    before.end = r.end;
    before.description.clone_from(&r.description);
    if let Some(t) = before.target_mut(account) {
        t.remote = Some(r.remote.clone());
        t.client_id.clone_from(&r.client_id);
        t.project_id.clone_from(&r.project_id);
        t.activity_id.clone_from(&r.activity_id);
    }
    before
}

/// Queues re-creating an entry the provider lost.
fn recreate(store: &Store, mut entry: TimeEntry, account: AccountId) -> Result<(), StoreError> {
    if let Some(t) = entry.target_mut(account) {
        t.remote = None;
        t.state = SyncState::Pending;
    }
    store.save_entry(&entry)?;
    store.enqueue(entry.id, account, Op::for_new(&entry), None)?;
    Ok(())
}

/// Removes an entry deleted by someone else; other providers get pending deletes.
fn take_deletion(
    store: &Store,
    mut entry: TimeEntry,
    account: AccountId,
    now: Timestamp,
) -> Result<(), StoreError> {
    store.drop_ops(entry.id, account)?;
    entry
        .targets
        .retain(|t| t.account_id != account && t.remote.is_some());
    if entry.targets.is_empty() {
        return store.purge_entry(entry.id);
    }
    for t in &mut entry.targets {
        t.state = SyncState::PendingDelete;
    }
    entry.deleted = true;
    entry.updated_at = now;
    store.save_entry(&entry)
}

/// Merges the provider's entries for `range` into the store.
pub fn merge(
    store: &Store,
    provider: &dyn Provider,
    account: AccountId,
    range: DateRange,
    remote: &[RemoteEntry],
    now: Timestamp,
) -> Result<MergeReport, StoreError> {
    store.tx(|s| {
        let catalog = s.catalog(account)?;
        let mut report = MergeReport::default();
        let mut seen = HashSet::new();
        // Entries with queued local changes are left to the push.
        let mut queued = s.queued_entries(account)?;
        for r in remote {
            seen.insert(r.remote.key.clone());
            let Some(entry) = s.entry_by_remote(account, &r.remote.key)? else {
                if r.deleted {
                    continue;
                }
                if r.end.is_none()
                    && let Some(running) = s.running_entry()? {
                        tracing::warn!(remote = %r.remote.key, local = %running.id, "remote running entry not imported: another entry runs locally");
                        continue;
                    }
                let mut entry = TimeEntry::started(r.start);
                entry.targets.push(SyncTarget::new(account, r.sync_mode));
                take_remote(&mut entry, account, &catalog, r, now);
                s.save_entry(&entry)?;
                report.imported += 1;
                continue;
            };
            let foreign = provider.is_foreign_change(r);
            if r.deleted {
                if foreign {
                    take_deletion(s, entry, account, now)?;
                    report.taken += 1;
                } else if !entry.deleted && queued.insert(entry.id) {
                    recreate(s, entry, account)?;
                    report.restored += 1;
                }
                continue;
            }
            let Some(target) = entry.target(account) else { continue };
            if provider.matches_local(&entry, target, r) {
                // Same entry: keep the provider's latest ids (e.g. which punch ends it).
                if target.remote.as_ref() != Some(&r.remote) && !queued.contains(&entry.id) {
                    let mut entry = entry;
                    if let Some(t) = entry.target_mut(account) {
                        t.remote = Some(r.remote.clone());
                    }
                    s.save_entry(&entry)?;
                }
                continue;
            }
            if foreign {
                s.drop_ops(entry.id, account)?;
                let mut entry = entry;
                take_remote(&mut entry, account, &catalog, r, now);
                entry.deleted = false;
                s.save_entry(&entry)?;
                report.taken += 1;
            } else if !entry.deleted && queued.insert(entry.id) {
                let before = as_remote(&entry, account, r);
                let mut entry = entry;
                if let Some(t) = entry.target_mut(account) {
                    t.state = SyncState::Pending;
                }
                s.save_entry(&entry)?;
                s.enqueue(entry.id, account, Op::Update, Some(&before))?;
                report.restored += 1;
            }
        }
        // Synced entries fully inside the range that the provider no longer lists
        // were deleted there by the user: create them again.
        for entry in s.targeted_entries_in(account, range)? {
            let inside = range.encloses(entry.start, entry.end);
            let Some(t) = entry.target(account) else { continue };
            let Some(key) = t.remote.as_ref().map(|r| r.key.clone()) else { continue };
            if !inside || entry.deleted || seen.contains(&key) || !queued.insert(entry.id) {
                continue;
            }
            recreate(s, entry, account)?;
            report.restored += 1;
        }
        Ok(report)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Client, EntryKind, Project, RemoteRef, SyncMode};
    use crate::store::tests::{account, at, day};
    use crate::testing::FakeProvider;

    struct Env {
        store: Store,
        a: AccountId,
        b: AccountId,
        fake: FakeProvider,
    }

    fn env() -> Env {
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
                        id: "c1".into(),
                        name: "Acme".into(),
                        archived: false,
                        color: None,
                    }],
                    projects: vec![Project {
                        id: "p1".into(),
                        name: "Web".into(),
                        client_id: Some("c1".into()),
                        archived: false,
                        color: None,
                    }],
                    ..Catalog::default()
                },
            )
            .unwrap();
        Env {
            store,
            a: a.id,
            b: b.id,
            fake: FakeProvider::new(),
        }
    }

    fn remote(key: &str, start: (u32, u32), end: Option<(u32, u32)>) -> RemoteEntry {
        RemoteEntry {
            remote: RemoteRef::new(key),
            sync_mode: SyncMode::Timer,
            kind: EntryKind::Work,
            start: at(start.0, start.1),
            end: end.map(|(h, m)| at(h, m)),
            client_id: None,
            project_id: Some("p1".into()),
            activity_id: None,
            description: "work".into(),
            deleted: false,
            modified_by: None,
            locked: false,
        }
    }

    /// A local entry synced as `key` to A (and B when `both`).
    fn local(env: &Env, key: &str, both: bool) -> TimeEntry {
        let r = remote(key, (17, 0), Some((18, 30)));
        let mut e = TimeEntry::started(r.start);
        e.targets.push(SyncTarget::new(env.a, SyncMode::Timer));
        if both {
            let mut t = SyncTarget::new(env.b, SyncMode::Timer);
            t.remote = Some(RemoteRef::new("b-1"));
            t.state = SyncState::Synced;
            e.targets.push(t);
        }
        take_remote(
            &mut e,
            env.a,
            &env.store.catalog(env.a).unwrap(),
            &r,
            at(18, 30),
        );
        for t in &mut e.targets {
            t.state = SyncState::Synced;
        }
        env.store.save_entry(&e).unwrap();
        e
    }

    fn run(env: &Env, remote: &[RemoteEntry]) -> MergeReport {
        merge(&env.store, &env.fake, env.a, day(), remote, at(20, 0)).unwrap()
    }

    fn ops(env: &Env) -> Vec<Op> {
        env.store
            .queue(env.a)
            .unwrap()
            .into_iter()
            .map(|q| q.op)
            .collect()
    }

    #[test]
    fn remote_only_entry_is_imported_with_names() {
        let env = env();
        let report = run(&env, &[remote("r1", (9, 0), Some((10, 0)))]);
        assert_eq!(
            report,
            MergeReport {
                imported: 1,
                ..MergeReport::default()
            }
        );
        let e = env.store.entry_by_remote(env.a, "r1").unwrap().unwrap();
        assert_eq!(e.project.as_deref(), Some("Web"));
        assert_eq!(e.client.as_deref(), Some("Acme"));
        assert_eq!(e.target(env.a).unwrap().state, SyncState::Synced);
        // Second pull: nothing changes.
        assert_eq!(
            run(&env, &[remote("r1", (9, 0), Some((10, 0)))]),
            MergeReport::default()
        );
        assert_eq!(ops(&env), Vec::new());
    }

    #[test]
    fn running_entry_from_another_device_is_imported() {
        let env = env();
        run(&env, &[remote("r1", (9, 0), None)]);
        assert!(env.store.running_entry().unwrap().is_some());
    }

    #[test]
    fn own_remote_edit_is_restored() {
        let env = env();
        let e = local(&env, "r1", false);
        let mut edited = remote("r1", (17, 0), Some((19, 0)));
        edited.description = "edited in web".into();
        assert_eq!(run(&env, &[edited]).restored, 1);
        let after = env.store.entry(e.id).unwrap().unwrap();
        assert_eq!(after.end, Some(at(18, 30)));
        assert_eq!(after.description, "work");
        let queue = env.store.queue(env.a).unwrap();
        assert_eq!(queue[0].op, Op::Update);
        assert_eq!(queue[0].before.as_ref().unwrap().end, Some(at(19, 0)));
    }

    #[test]
    fn own_remote_delete_is_recreated() {
        let env = env();
        let e = local(&env, "r1", false);
        assert_eq!(run(&env, &[]).restored, 1);
        assert_eq!(ops(&env), [Op::Create]);
        let after = env.store.entry(e.id).unwrap().unwrap();
        assert!(!after.deleted);
        assert_eq!(after.target(env.a).unwrap().remote, None);
        // Reported as archived, not foreign: same.
        let env = env_with_deleted(false);
        assert_eq!(ops(&env), [Op::Create]);
    }

    fn env_with_deleted(foreign: bool) -> Env {
        let env = env();
        local(&env, "r1", true);
        let mut gone = remote("r1", (17, 0), Some((18, 30)));
        gone.deleted = true;
        if foreign {
            env.fake.state.lock().unwrap().foreign.push("r1".into());
        }
        run(&env, &[gone]);
        env
    }

    #[test]
    fn foreign_edit_is_taken_and_other_provider_outdated() {
        let env = env();
        let e = local(&env, "r1", true);
        env.store
            .enqueue(e.id, env.a, Op::Update, Some(&e))
            .unwrap();
        env.fake.state.lock().unwrap().foreign.push("r1".into());
        let corrected = remote("r1", (17, 0), Some((17, 30)));
        assert_eq!(run(&env, &[corrected]).taken, 1);
        let after = env.store.entry(e.id).unwrap().unwrap();
        assert_eq!(after.end, Some(at(17, 30)));
        assert_eq!(after.target(env.a).unwrap().state, SyncState::Synced);
        assert_eq!(after.target(env.b).unwrap().state, SyncState::Outdated);
        assert!(ops(&env).is_empty(), "queued local change dropped");
    }

    #[test]
    fn foreign_delete_is_taken() {
        let env = env_with_deleted(true);
        let all = env.store.all_entries().unwrap();
        assert_eq!(all.len(), 1);
        assert!(all[0].deleted);
        assert_eq!(all[0].targets.len(), 1);
        assert_eq!(all[0].targets[0].state, SyncState::PendingDelete);
        assert_eq!(env.store.entries_in(day()).unwrap(), Vec::new());
        assert_eq!(ops(&env), Vec::new());
    }

    #[test]
    fn foreign_delete_without_other_providers_purges() {
        let env = env();
        let e = local(&env, "r1", false);
        env.fake.state.lock().unwrap().foreign.push("r1".into());
        let mut gone = remote("r1", (17, 0), Some((18, 30)));
        gone.deleted = true;
        run(&env, &[gone]);
        assert_eq!(env.store.entry(e.id).unwrap(), None);
    }

    #[test]
    fn equal_entries_refresh_remote_ids() {
        let env = env();
        let e = local(&env, "r1", false);
        let mut r = remote("r1", (17, 0), Some((18, 30)));
        r.remote = r.remote.with("out", "o-1");
        assert_eq!(run(&env, &[r]), MergeReport::default());
        let after = env.store.entry(e.id).unwrap().unwrap();
        assert_eq!(
            after
                .target(env.a)
                .unwrap()
                .remote
                .as_ref()
                .unwrap()
                .get("out"),
            Some("o-1")
        );
        assert_eq!(ops(&env), Vec::new());
    }

    #[test]
    fn equal_entries_change_nothing() {
        let env = env();
        let e = local(&env, "r1", false);
        assert_eq!(
            run(&env, &[remote("r1", (17, 0), Some((18, 30)))]),
            MergeReport::default()
        );
        assert_eq!(env.store.entry(e.id).unwrap().unwrap(), e);
        assert_eq!(ops(&env), Vec::new());
    }

    #[test]
    fn entries_with_queued_changes_are_left_to_the_push() {
        let env = env();
        let e = local(&env, "r1", false);
        env.store
            .enqueue(e.id, env.a, Op::Update, Some(&e))
            .unwrap();
        assert_eq!(
            run(&env, &[remote("r1", (17, 0), Some((19, 0)))]),
            MergeReport::default()
        );
        assert_eq!(ops(&env), [Op::Update]);
    }

    #[test]
    fn remote_running_entry_is_not_imported_while_one_runs_locally() {
        let env = env();
        env.store.save_entry(&TimeEntry::started(at(8, 0))).unwrap();
        assert_eq!(run(&env, &[remote("r1", (9, 0), None)]).imported, 0);
    }
}
