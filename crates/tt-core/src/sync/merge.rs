//! Pull and merge: reconciling the current provider's entries with local data.
//!
//! The provider wins: entries unknown locally are imported, and changes and
//! deletions of synced entries are taken into local data; other providers
//! become outdated / pending delete. Local changes not sent yet are kept for
//! the push, except when the provider's version is foreign (someone else's
//! edit, approved/locked periods): that one drops them.

use std::collections::HashSet;

use jiff::Timestamp;

use super::local;
use crate::model::{AccountId, Catalog, SyncState, SyncTarget, TimeEntry};
use crate::provider::{DateRange, Provider, RemoteEntry};
use crate::store::{Store, StoreError};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct MergeReport {
    pub imported: usize,
    /// Remote changes and deletions taken into local data.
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
    // The catalog may lack an unchanged item, e.g. an archived project.
    let known = entry
        .target(account)
        .filter(|t| t.remote.is_some())
        .cloned();
    let same = |id: fn(&SyncTarget) -> &Option<String>, new: &Option<String>| {
        known.as_ref().is_some_and(|t| id(t) == new)
    };
    if project.is_some() || !same(|t| &t.project_id, &r.project_id) {
        entry.client = client;
        entry.project = project;
    }
    if activity.is_some() || !same(|t| &t.activity_id, &r.activity_id) {
        entry.activity = activity;
    }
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

/// [`take_remote`], keeping the local times when the provider's are the same
/// at its precision (e.g. minutes, or only a date and a duration).
fn take_change(
    provider: &dyn Provider,
    entry: &mut TimeEntry,
    account: AccountId,
    catalog: &Catalog,
    r: &RemoteEntry,
    now: Timestamp,
) {
    let (start, end) = (entry.start, entry.end);
    take_remote(entry, account, catalog, r, now);
    let exact = TimeEntry {
        start,
        end,
        ..entry.clone()
    };
    if exact
        .target(account)
        .is_some_and(|t| provider.matches_local(&exact, t, r))
    {
        *entry = exact;
    }
}

/// Removes an entry deleted at the provider; other providers get pending deletes.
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

/// Merges the provider's entries for `range` into the store. Not `settled`:
/// a change was sent just before, which the list may still miss, so known
/// entries are left as they are.
pub fn merge(
    store: &Store,
    provider: &dyn Provider,
    account: AccountId,
    range: DateRange,
    remote: &[RemoteEntry],
    settled: bool,
    now: Timestamp,
) -> Result<MergeReport, StoreError> {
    store.tx(|s| {
        let catalog = s.catalog(account)?;
        let mut report = MergeReport::default();
        // Entries with queued local changes are left to the push.
        let queued = s.queued_entries(account)?;
        // Nor are those changed while another provider was current: the
        // catch-up question decides.
        let keep = |entry: &TimeEntry| {
            !settled
                || entry.deleted
                || queued.contains(&entry.id)
                || entry
                    .target(account)
                    .is_none_or(|t| t.state != SyncState::Synced)
        };
        // Synced entries inside the range that the provider no longer lists
        // were deleted there.
        let listed: HashSet<&str> = remote.iter().map(|r| r.remote.key.as_str()).collect();
        for entry in s.targeted_entries_in(account, range)? {
            let inside = entry.start >= range.start && entry.end.unwrap_or(now) <= range.end;
            let gone = entry
                .target(account)
                .and_then(|t| t.remote.as_ref())
                .is_some_and(|r| !listed.contains(r.key.as_str()));
            if inside && gone && !keep(&entry) {
                take_deletion(s, entry, account, now)?;
                report.taken += 1;
            }
        }
        // Running ones last: what they replaced has ended by then.
        let (ended, running): (Vec<_>, Vec<_>) =
            remote.iter().partition(|r| r.deleted || r.end.is_some());
        for r in ended.into_iter().chain(running) {
            let known = s.entry_by_remote(account, &r.remote.key)?;
            if known.is_none() && r.deleted {
                continue;
            }
            let foreign = provider.is_foreign_change(r);
            if let Some(entry) = &known {
                let Some(target) = entry.target(account) else { continue };
                if !r.deleted && provider.matches_local(entry, target, r) {
                    // Same entry: keep the provider's latest ids (e.g. which punch ends it).
                    if target.remote.as_ref() != Some(&r.remote) && !queued.contains(&entry.id) {
                        let mut entry = entry.clone();
                        if let Some(t) = entry.target_mut(account) {
                            t.remote = Some(r.remote.clone());
                        }
                        s.save_entry(&entry)?;
                    }
                    continue;
                }
                if !foreign && keep(entry) {
                    continue;
                }
            }
            if !r.deleted
                && r.end.is_none()
                && let Some(running) = s.running_entry()?
                && known.as_ref().is_none_or(|e| e.id != running.id)
            {
                tracing::warn!(remote = %r.remote.key, local = %running.id, "remote running entry not taken: another entry runs locally");
                continue;
            }
            match known {
                Some(entry) if r.deleted => {
                    take_deletion(s, entry, account, now)?;
                    report.taken += 1;
                }
                Some(mut entry) => {
                    s.drop_ops(entry.id, account)?;
                    take_change(provider, &mut entry, account, &catalog, r, now);
                    entry.deleted = false;
                    s.save_entry(&entry)?;
                    report.taken += 1;
                }
                None => {
                    let mut entry = TimeEntry::started(r.start);
                    entry.targets.push(SyncTarget::new(account, r.sync_mode));
                    take_remote(&mut entry, account, &catalog, r, now);
                    s.save_entry(&entry)?;
                    report.imported += 1;
                }
            }
        }
        Ok(report)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Client, EntryKind, Project, RemoteRef, SyncMode};
    use crate::store::Op;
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
        merge(&env.store, &env.fake, env.a, day(), remote, true, at(20, 0)).unwrap()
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
    fn remote_edit_is_taken() {
        let env = env();
        let e = local(&env, "r1", true);
        let mut edited = remote("r1", (17, 0), Some((19, 0)));
        edited.description = "edited in web".into();
        assert_eq!(run(&env, &[edited]).taken, 1);
        let after = env.store.entry(e.id).unwrap().unwrap();
        assert_eq!(after.end, Some(at(19, 0)));
        assert_eq!(after.description, "edited in web");
        assert_eq!(after.target(env.a).unwrap().state, SyncState::Synced);
        assert_eq!(after.target(env.b).unwrap().state, SyncState::Outdated);
        assert_eq!(ops(&env), Vec::new(), "nothing sent back");
    }

    /// Stopped on another device, also when something else was started there.
    #[test]
    fn entry_stopped_elsewhere_stops() {
        let env = env();
        run(&env, &[remote("r1", (9, 0), None)]);
        let e = env.store.running_entry().unwrap().unwrap();
        run(&env, &[remote("r1", (9, 0), Some((10, 0)))]);
        assert_eq!(env.store.running_entry().unwrap(), None);
        let after = env.store.entry(e.id).unwrap().unwrap();
        assert_eq!(after.end, Some(at(10, 0)));
        assert_eq!(ops(&env), Vec::new());

        run(&env, &[remote("r2", (11, 0), None)]);
        // The running one listed first.
        let switched = [
            remote("r3", (12, 0), None),
            remote("r2", (11, 0), Some((12, 0))),
        ];
        run(&env, &switched);
        let running = env.store.running_entry().unwrap().unwrap();
        assert_eq!(running.start, at(12, 0));
    }

    #[test]
    fn stop_not_sent_yet_is_kept() {
        let env = env();
        run(&env, &[remote("r1", (9, 0), None)]);
        let mut e = env.store.running_entry().unwrap().unwrap();
        e.end = Some(at(10, 0));
        env.store.save_entry(&e).unwrap();
        env.store.enqueue(e.id, env.a, Op::Stop, None).unwrap();
        run(&env, &[remote("r1", (9, 0), None)]);
        assert_eq!(env.store.running_entry().unwrap(), None);
        assert_eq!(ops(&env), [Op::Stop]);
    }

    #[test]
    fn entry_resumed_elsewhere_does_not_run_beside_a_local_one() {
        let env = env();
        let e = local(&env, "r1", false);
        env.store
            .save_entry(&TimeEntry::started(at(19, 0)))
            .unwrap();
        run(&env, &[remote("r1", (17, 0), None)]);
        assert_eq!(env.store.entry(e.id).unwrap().unwrap(), e);
    }

    #[test]
    fn remote_delete_is_taken() {
        // No longer listed.
        let env = env();
        let e = local(&env, "r1", false);
        assert_eq!(run(&env, &[]).taken, 1);
        assert_eq!(env.store.entry(e.id).unwrap(), None);
        assert_eq!(ops(&env), Vec::new());
        // Also while it runs.
        run(&env, &[remote("r2", (19, 0), None)]);
        run(&env, &[]);
        assert_eq!(env.store.running_entry().unwrap(), None);
        // Reported as archived.
        let env = env_with_deleted(false);
        assert!(env.store.all_entries().unwrap()[0].deleted);
        assert_eq!(ops(&env), Vec::new());
    }

    /// The list may be older than what was just sent.
    #[test]
    fn known_entries_are_kept_right_after_a_push() {
        let env = env();
        let e = local(&env, "r1", false);
        let run = |remote: &[RemoteEntry]| {
            merge(
                &env.store,
                &env.fake,
                env.a,
                day(),
                remote,
                false,
                at(20, 0),
            )
            .unwrap()
        };
        run(&[]);
        run(&[remote("r1", (17, 0), None)]);
        assert_eq!(env.store.entry(e.id).unwrap().unwrap(), e);
        assert_eq!(run(&[remote("r2", (9, 0), Some((10, 0)))]).imported, 1);
    }

    /// Changed while another provider was current: catch-up asks first.
    #[test]
    fn outdated_entries_are_left_to_catch_up() {
        let env = env();
        let mut e = local(&env, "r1", false);
        e.target_mut(env.a).unwrap().state = SyncState::Outdated;
        env.store.save_entry(&e).unwrap();
        run(&env, &[remote("r1", (17, 0), Some((19, 0)))]);
        run(&env, &[]);
        assert_eq!(env.store.entry(e.id).unwrap().unwrap(), e);
        assert_eq!(ops(&env), Vec::new());
    }

    #[test]
    fn edit_keeps_exact_times_and_names_the_catalog_lacks() {
        let env = env();
        let mut e = local(&env, "r1", false);
        e.start += jiff::SignedDuration::from_millis(400);
        env.store.save_entry(&e).unwrap();
        env.store
            .replace_catalog(env.a, &Catalog::default())
            .unwrap();
        let mut edited = remote("r1", (17, 0), Some((18, 30)));
        edited.description = "edited in web".into();
        run(&env, &[edited]);
        let after = env.store.entry(e.id).unwrap().unwrap();
        assert_eq!(after.description, "edited in web");
        assert_eq!(after.start, e.start);
        assert_eq!(after.project.as_deref(), Some("Web"));
        assert_eq!(after.client.as_deref(), Some("Acme"));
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
