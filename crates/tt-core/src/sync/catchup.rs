//! Catch-up sync: when a provider becomes current, it receives the entries it
//! is missing, the ones changed while it was not current and pending deletes,
//! after one `Sync N entries to <provider>?` question.

use std::collections::HashSet;

use jiff::Timestamp;

use crate::catalog;
use crate::model::{AccountId, Catalog, EntryId, SyncMode, SyncState, TimeEntry};
use crate::store::{Op, Store, StoreError};

/// What a catch-up would send.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CatchUpPlan {
    pub account: AccountId,
    /// Entries the provider does not have yet, oldest first.
    pub new: Vec<EntryId>,
    pub outdated: Vec<EntryId>,
    pub pending_delete: Vec<EntryId>,
    /// New entries whose names have no match in the provider's catalog.
    pub unmatched: Vec<Unmatched>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unmatched {
    pub entry: EntryId,
    pub start: Timestamp,
    pub names: Vec<String>,
}

impl CatchUpPlan {
    /// N in "Sync N entries?".
    pub fn total(&self) -> usize {
        self.new.len() + self.outdated.len() + self.pending_delete.len()
    }

    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }
}

/// Whether the provider still needs to receive this entry as new.
fn is_new(entry: &TimeEntry, account: AccountId, queued: bool) -> bool {
    match entry.target(account) {
        None => true,
        // A running entry the provider keeps locally until it stops is not missing.
        Some(t) => {
            t.remote.is_none()
                && !queued
                && !entry.is_running()
                && t.state != SyncState::PendingDelete
        }
    }
}

/// Plans the catch-up for `account` against its (refreshed) catalog. Breaks
/// stay local unless the provider records `breaks`.
pub fn plan(
    store: &Store,
    account: AccountId,
    catalog: &Catalog,
    breaks: bool,
) -> Result<CatchUpPlan, StoreError> {
    let mut plan = CatchUpPlan {
        account,
        ..CatchUpPlan::default()
    };
    let queued_entries = store.queued_entries(account)?;
    for entry in store.all_entries()? {
        let queued = queued_entries.contains(&entry.id);
        if entry.deleted {
            if entry
                .target(account)
                .is_some_and(|t| t.state == SyncState::PendingDelete)
            {
                plan.pending_delete.push(entry.id);
            }
            continue;
        }
        if is_new(&entry, account, queued) && (breaks || !entry.is_break()) {
            plan.new.push(entry.id);
            let names = catalog::match_entry(catalog, &entry).unmatched;
            if !names.is_empty() {
                plan.unmatched.push(Unmatched {
                    entry: entry.id,
                    start: entry.start,
                    names,
                });
            }
        } else if entry
            .target(account)
            .is_some_and(|t| t.state == SyncState::Outdated)
        {
            plan.outdated.push(entry.id);
        }
    }
    Ok(plan)
}

/// Queues the plan: `create` oldest first (running entries `start`), then
/// `update` and `delete`. With `include_unmatched` false, entries with
/// unmatched names stay unsynced for this provider. Returns the number queued.
pub fn apply(
    store: &Store,
    plan: &CatchUpPlan,
    catalog: &Catalog,
    mode: SyncMode,
    include_unmatched: bool,
) -> Result<usize, StoreError> {
    let account = plan.account;
    let excluded: HashSet<EntryId> = if include_unmatched {
        HashSet::new()
    } else {
        plan.unmatched.iter().map(|u| u.entry).collect()
    };
    store.tx(|s| {
        let mut queued = 0;
        for id in plan.new.iter().filter(|id| !excluded.contains(id)) {
            let Some(mut entry) = s.entry(*id)?.filter(|e| !e.deleted) else {
                continue;
            };
            entry.targets.retain(|t| t.account_id != account);
            entry
                .targets
                .push(catalog::new_target(account, mode, catalog, &entry));
            s.save_entry(&entry)?;
            s.enqueue(entry.id, account, Op::for_new(&entry), None)?;
            queued += 1;
        }
        for id in &plan.outdated {
            let Some(mut entry) = s.entry(*id)? else {
                continue;
            };
            catalog::retarget(&mut entry, account, catalog);
            s.save_entry(&entry)?;
            s.enqueue(entry.id, account, Op::Update, None)?;
            queued += 1;
        }
        for id in &plan.pending_delete {
            let Some(mut entry) = s.entry(*id)? else {
                continue;
            };
            let snapshot = entry.clone();
            if let Some(t) = entry.target_mut(account) {
                t.state = SyncState::Pending;
            }
            s.save_entry(&entry)?;
            s.enqueue(entry.id, account, Op::Delete, Some(&snapshot))?;
            queued += 1;
        }
        Ok(queued)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Project, RemoteRef};
    use crate::store::tests::{account, at};
    use crate::sync::local::{self, Current};

    struct Env {
        store: Store,
        jibble: AccountId,
        clockify: AccountId,
        catalog: Catalog,
    }

    fn env() -> Env {
        let store = Store::open_in_memory().unwrap();
        let j = account("Jibble");
        let c = account("Clockify");
        store.insert_account(&j).unwrap();
        store.insert_account(&c).unwrap();
        let catalog = Catalog {
            projects: vec![Project {
                id: "p-web".into(),
                name: "Website".into(),
                client_id: None,
                archived: false,
                color: None,
            }],
            ..Catalog::default()
        };
        Env {
            store,
            jibble: j.id,
            clockify: c.id,
            catalog,
        }
    }

    fn cur(account: AccountId, catalog: &Catalog) -> Current {
        Current {
            account,
            default_mode: SyncMode::Timer,
            catalog: catalog.clone(),
        }
    }

    fn finished(h: u32, project: Option<&str>) -> TimeEntry {
        let mut e = TimeEntry::started(at(h, 0));
        e.end = Some(at(h, 30));
        e.project = project.map(str::to_owned);
        e
    }

    /// Marks every target of `account` as accepted by the provider.
    fn mark_synced(store: &Store, account: AccountId) {
        for mut e in store.all_entries().unwrap() {
            let key = format!("r-{}", e.id);
            if let Some(t) = e.target_mut(account) {
                t.remote = Some(RemoteRef::new(key));
                t.state = SyncState::Synced;
                store.save_entry(&e).unwrap();
            }
            store.drop_ops(e.id, account).unwrap();
        }
    }

    #[test]
    fn local_entries_are_offered_on_login() {
        let env = env();
        for h in 0..40 {
            local::record_new(&env.store, None, finished(h % 20, None), None).unwrap();
        }
        let plan = plan(&env.store, env.jibble, &env.catalog, true).unwrap();
        assert_eq!(plan.total(), 40);
        assert_eq!(
            apply(&env.store, &plan, &env.catalog, SyncMode::HourEntry, true).unwrap(),
            40
        );
        let queue = env.store.queue(env.jibble).unwrap();
        assert_eq!(queue.len(), 40);
        assert!(queue.iter().all(|q| q.op == Op::Create));
        // Oldest first.
        let starts: Vec<_> = queue
            .iter()
            .map(|q| env.store.entry(q.entry_id).unwrap().unwrap().start)
            .collect();
        assert!(starts.windows(2).all(|w| w[0] <= w[1]));
        let e = env.store.entry(queue[0].entry_id).unwrap().unwrap();
        assert_eq!(e.target(env.jibble).unwrap().sync_mode, SyncMode::HourEntry);
        // Nothing more to offer afterwards.
        assert!(
            super::plan(&env.store, env.jibble, &env.catalog, true)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn switching_back_counts_new_outdated_and_deleted() {
        let env = env();
        let c = &env.catalog;
        // Six entries synced to both providers.
        let mut ids = Vec::new();
        for h in 1..=6 {
            let e = local::record_new(
                &env.store,
                Some(&cur(env.jibble, c)),
                finished(h, None),
                None,
            )
            .unwrap();
            ids.push(e.id);
        }
        mark_synced(&env.store, env.jibble);
        let plan0 = plan(&env.store, env.clockify, c, true).unwrap();
        apply(&env.store, &plan0, c, SyncMode::Timer, true).unwrap();
        mark_synced(&env.store, env.clockify);
        assert!(plan(&env.store, env.clockify, c, true).unwrap().is_empty());

        // While Jibble is current: 2 edited, 1 deleted, 3 created.
        for id in &ids[..2] {
            let mut e = env.store.entry(*id).unwrap().unwrap();
            e.description = "edited".into();
            local::record_edit(&env.store, Some(&cur(env.jibble, c)), e, None, at(20, 0)).unwrap();
        }
        local::record_delete(&env.store, Some(&cur(env.jibble, c)), ids[2], at(20, 0)).unwrap();
        for h in 10..13 {
            local::record_new(
                &env.store,
                Some(&cur(env.jibble, c)),
                finished(h, None),
                None,
            )
            .unwrap();
        }

        let plan = plan(&env.store, env.clockify, c, true).unwrap();
        assert_eq!(
            (
                plan.new.len(),
                plan.outdated.len(),
                plan.pending_delete.len()
            ),
            (3, 2, 1)
        );
        assert_eq!(plan.total(), 6);
        apply(&env.store, &plan, c, SyncMode::Timer, true).unwrap();
        let ops: Vec<_> = env
            .store
            .queue(env.clockify)
            .unwrap()
            .into_iter()
            .map(|q| q.op)
            .collect();
        assert_eq!(
            ops,
            [
                Op::Create,
                Op::Create,
                Op::Create,
                Op::Update,
                Op::Update,
                Op::Delete
            ]
        );
    }

    #[test]
    fn unmatched_names_can_be_excluded() {
        let env = env();
        for h in 0..3 {
            local::record_new(&env.store, None, finished(h, Some("Unknown project")), None)
                .unwrap();
        }
        for h in 3..5 {
            local::record_new(&env.store, None, finished(h, Some("website")), None).unwrap();
        }
        let plan = plan(&env.store, env.jibble, &env.catalog, true).unwrap();
        assert_eq!(plan.total(), 5);
        assert_eq!(plan.unmatched.len(), 3);
        assert_eq!(plan.unmatched[0].names, ["Project \"Unknown project\""]);
        assert_eq!(
            apply(&env.store, &plan, &env.catalog, SyncMode::Timer, false).unwrap(),
            2
        );
        let queue = env.store.queue(env.jibble).unwrap();
        let e = env.store.entry(queue[0].entry_id).unwrap().unwrap();
        assert_eq!(
            e.target(env.jibble).unwrap().project_id.as_deref(),
            Some("p-web")
        );
        // The excluded 3 stay unsynced and are offered again later.
        assert_eq!(
            super::plan(&env.store, env.jibble, &env.catalog, true)
                .unwrap()
                .new
                .len(),
            3
        );
    }

    #[test]
    fn included_unmatched_entries_sync_without_those_fields() {
        let env = env();
        local::record_new(&env.store, None, finished(1, Some("Unknown")), None).unwrap();
        let plan = plan(&env.store, env.jibble, &env.catalog, true).unwrap();
        apply(&env.store, &plan, &env.catalog, SyncMode::Timer, true).unwrap();
        let e = &env.store.all_entries().unwrap()[0];
        assert_eq!(e.target(env.jibble).unwrap().project_id, None);
        assert_eq!(e.project.as_deref(), Some("Unknown"));
    }

    #[test]
    fn breaks_stay_local_for_providers_without_breaks() {
        let env = env();
        let mut lunch = crate::breaks::entry("Lunch", at(12, 0), at(12, 0));
        lunch.end = Some(at(12, 30));
        local::record_new(&env.store, None, lunch, None).unwrap();
        local::record_new(&env.store, None, finished(9, None), None).unwrap();
        assert_eq!(
            plan(&env.store, env.jibble, &env.catalog, false)
                .unwrap()
                .new
                .len(),
            1
        );
        assert_eq!(
            plan(&env.store, env.jibble, &env.catalog, true)
                .unwrap()
                .new
                .len(),
            2
        );
    }

    #[test]
    fn nothing_to_sync_gives_empty_plan() {
        let env = env();
        local::record_new(
            &env.store,
            Some(&cur(env.jibble, &env.catalog)),
            finished(1, None),
            None,
        )
        .unwrap();
        // Queued for the current provider already: not new.
        assert!(
            plan(&env.store, env.jibble, &env.catalog, true)
                .unwrap()
                .is_empty()
        );
        mark_synced(&env.store, env.jibble);
        assert!(
            plan(&env.store, env.jibble, &env.catalog, true)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn running_entry_with_local_only_target_is_not_offered_again() {
        let env = env();
        let e = local::record_new(
            &env.store,
            Some(&cur(env.jibble, &env.catalog)),
            TimeEntry::started(at(9, 0)),
            None,
        )
        .unwrap();
        // The start was handled locally (e.g. Jibble hour entry mode): no remote, nothing queued.
        env.store.drop_ops(e.id, env.jibble).unwrap();
        assert!(
            plan(&env.store, env.jibble, &env.catalog, true)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn running_entry_is_started_not_created() {
        let env = env();
        local::record_new(&env.store, None, TimeEntry::started(at(9, 0)), None).unwrap();
        let plan = plan(&env.store, env.jibble, &env.catalog, true).unwrap();
        apply(&env.store, &plan, &env.catalog, SyncMode::Timer, true).unwrap();
        assert_eq!(env.store.queue(env.jibble).unwrap()[0].op, Op::Start);
    }
}
