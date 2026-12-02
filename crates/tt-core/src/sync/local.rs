//! Local-first changes: every change is saved to the store at once and queued
//! for the current provider only. Other providers that have the entry are
//! marked outdated (edit) or pending delete (delete), without prompts.

use std::fmt;

use jiff::Timestamp;

use crate::catalog;
use crate::model::{AccountId, Catalog, EntryId, SyncMode, SyncState, TimeEntry};
use crate::store::{Op, QueueItem, Store, StoreError};

/// The provider that syncs live; `None` everywhere below = local-only mode.
#[derive(Debug, Clone)]
pub struct Current {
    pub account: AccountId,
    pub default_mode: SyncMode,
    pub catalog: Catalog,
}

impl Current {
    /// The current account with its cached catalog; `None` in local-only mode.
    pub fn load(store: &Store) -> std::result::Result<Option<Self>, StoreError> {
        let Some(account) = store.current_account_record()? else {
            return Ok(None);
        };
        Ok(Some(Self {
            account: account.id,
            default_mode: account.default_sync_mode,
            catalog: store.catalog(account.id)?,
        }))
    }
}

#[derive(Debug)]
pub enum ChangeError {
    Store(StoreError),
    NotFound(EntryId),
    AlreadyRunning(EntryId),
    NotRunning(EntryId),
}

impl fmt::Display for ChangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Store(e) => e.fmt(f),
            Self::NotFound(_) => f.write_str("the entry no longer exists"),
            Self::AlreadyRunning(_) => f.write_str("another entry is already running"),
            Self::NotRunning(_) => f.write_str("the entry is not running"),
        }
    }
}

impl std::error::Error for ChangeError {}

impl From<StoreError> for ChangeError {
    fn from(e: StoreError) -> Self {
        Self::Store(e)
    }
}

pub type Result<T> = std::result::Result<T, ChangeError>;

fn load(store: &Store, id: EntryId) -> Result<TimeEntry> {
    store
        .entry(id)?
        .filter(|e| !e.deleted)
        .ok_or(ChangeError::NotFound(id))
}

/// Refuses a second running entry (a running break counts).
fn ensure_single_running(store: &Store, entry: &TimeEntry) -> Result<()> {
    match store.running_entry()?.filter(|r| r.id != entry.id) {
        Some(running) if entry.is_running() => Err(ChangeError::AlreadyRunning(running.id)),
        _ => Ok(()),
    }
}

/// Marks every target except `current`'s as outdated. Targets the provider
/// never accepted stay as they are (catch-up creates them).
pub(crate) fn mark_others_outdated(entry: &mut TimeEntry, current: Option<AccountId>) {
    for t in &mut entry.targets {
        if Some(t.account_id) != current
            && t.remote.is_some()
            && t.state != SyncState::PendingDelete
        {
            t.state = SyncState::Outdated;
        }
    }
}

/// Saves a new entry (running or finished) and queues `start` or `create`.
pub fn record_new(
    store: &Store,
    current: Option<&Current>,
    mut entry: TimeEntry,
    mode: Option<SyncMode>,
) -> Result<TimeEntry> {
    store.tx(|s| {
        ensure_single_running(s, &entry)?;
        entry.targets.clear();
        if let Some(c) = current {
            entry.targets.push(catalog::new_target(
                c.account,
                mode.unwrap_or(c.default_mode),
                &c.catalog,
                &entry,
            ));
        }
        s.save_entry(&entry)?;
        if let Some(c) = current {
            s.enqueue(entry.id, c.account, Op::for_new(&entry), None)?;
        }
        Ok(entry)
    })
}

/// Starts `entry`: a running entry is stopped at its start first (a switch),
/// so the provider gets the stop before the start.
pub fn record_start(
    store: &Store,
    current: Option<&Current>,
    entry: TimeEntry,
    mode: Option<SyncMode>,
    now: Timestamp,
) -> Result<TimeEntry> {
    store.tx(|s| {
        if let Some(running) = s.running_entry()? {
            record_stop(s, current, running.id, entry.start, now)?;
        }
        record_new(s, current, entry, mode)
    })
}

/// Ends the running entry at `end` and queues `stop`.
pub fn record_stop(
    store: &Store,
    current: Option<&Current>,
    id: EntryId,
    end: Timestamp,
    now: Timestamp,
) -> Result<TimeEntry> {
    store.tx(|s| {
        let mut entry = load(s, id)?;
        if !entry.is_running() {
            return Err(ChangeError::NotRunning(id));
        }
        entry.end = Some(end);
        entry.updated_at = now;
        let account = current.map(|c| c.account);
        if let Some(t) = account.and_then(|a| entry.target_mut(a)) {
            t.state = SyncState::Pending;
            s.enqueue(id, t.account_id, Op::Stop, None)?;
            // A change by the user resumes a rejected entry's sync.
            s.resume_entry(id, t.account_id)?;
        }
        mark_others_outdated(&mut entry, account);
        s.save_entry(&entry)?;
        Ok(entry)
    })
}

/// Saves an edited entry and queues `update` with the before-state. A
/// queued create, start or update not yet being sent already carries the
/// latest values, so repeated edits keep one operation with the original
/// before-state. With `mode` different from the target's sync mode, the entry
/// is removed at the provider and created again in the new mode.
pub fn record_edit(
    store: &Store,
    current: Option<&Current>,
    mut after: TimeEntry,
    mode: Option<SyncMode>,
    now: Timestamp,
) -> Result<TimeEntry> {
    store.tx(|s| {
        let before = load(s, after.id)?;
        ensure_single_running(s, &after)?;
        after.targets.clone_from(&before.targets);
        after.deleted = false;
        let account = current.map(|c| c.account);
        let new_mode = mode.filter(|m| {
            account
                .and_then(|a| before.target(a))
                .is_some_and(|t| t.sync_mode != *m)
        });
        if before.same_content(&after) && new_mode.is_none() {
            return Ok(before);
        }
        after.updated_at = now;
        if let Some(c) = current
            && catalog::retarget(&mut after, c.account, &c.catalog)
        {
            let unsent = s.unsent_ops(after.id, c.account)?;
            if let Some(mode) = new_mode {
                change_mode(s, c.account, &before, &mut after, mode, &unsent)?;
            } else if !unsent
                .iter()
                .any(|q| matches!(q.op, Op::Create | Op::Start | Op::Update))
            {
                s.enqueue(after.id, c.account, Op::Update, Some(&before))?;
            }
            // A change by the user resumes a rejected entry's sync.
            s.resume_entry(after.id, c.account)?;
        }
        mark_others_outdated(&mut after, account);
        s.save_entry(&after)?;
        Ok(after)
    })
}

/// Queues the sync-mode change: unsent operations are dropped, the record
/// at the provider (if any, or one an operation being sent may create) is
/// deleted, and the entry is created again in `mode`. The local entry keeps
/// its id and data; its remote stays until the provider confirms the delete.
fn change_mode(
    s: &Store,
    account: AccountId,
    before: &TimeEntry,
    after: &mut TimeEntry,
    mode: SyncMode,
    unsent: &[QueueItem],
) -> Result<()> {
    for q in unsent {
        s.remove_queue_item(q.id)?;
    }
    // The first dropped update knows the provider's version.
    let remote_version = unsent
        .iter()
        .find_map(|q| q.before.as_ref().filter(|_| q.op == Op::Update))
        .unwrap_or(before);
    let target = after.target_mut(account).expect("retargeted");
    target.sync_mode = mode;
    if target.remote.is_some() || s.has_ops(after.id, account)? {
        s.enqueue(after.id, account, Op::Delete, Some(remote_version))?;
    }
    s.enqueue(after.id, account, Op::for_new(after), None)?;
    Ok(())
}

/// Deletes an entry locally: it disappears at once, the current provider gets a
/// queued `delete`, other providers keep a pending-delete tombstone.
pub fn record_delete(
    store: &Store,
    current: Option<&Current>,
    id: EntryId,
    now: Timestamp,
) -> Result<()> {
    store.tx(|s| {
        let mut entry = load(s, id)?;
        let snapshot = entry.clone();
        entry.deleted = true;
        entry.updated_at = now;
        let account = current.map(|c| c.account);
        // A target without a remote id whose create/start is still queued (or
        // in flight) is kept, so the delete follows it; otherwise the provider
        // never had the entry.
        let mut never_sent = Vec::new();
        for t in &entry.targets {
            if t.remote.is_none() && !s.has_ops(id, t.account_id)? {
                never_sent.push(t.account_id);
            }
        }
        entry.targets.retain_mut(|t| {
            if never_sent.contains(&t.account_id) {
                return false;
            }
            t.state = if Some(t.account_id) == account {
                SyncState::Pending
            } else {
                SyncState::PendingDelete
            };
            true
        });
        if entry.targets.is_empty() {
            return Ok(s.purge_entry(id)?);
        }
        if let Some(a) = account.filter(|a| entry.target(*a).is_some()) {
            s.enqueue(id, a, Op::Delete, Some(&snapshot))?;
            s.resume_entry(id, a)?;
        }
        s.save_entry(&entry)?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{RemoteRef, SyncTarget};
    use crate::store::tests::at;

    fn setup() -> (Store, AccountId, AccountId) {
        let store = Store::open_in_memory().unwrap();
        let a = crate::store::tests::account("Jibble");
        let b = crate::store::tests::account("Clockify");
        store.insert_account(&a).unwrap();
        store.insert_account(&b).unwrap();
        (store, a.id, b.id)
    }

    fn current(account: AccountId, catalog: &Catalog) -> Current {
        Current {
            account,
            default_mode: SyncMode::Timer,
            catalog: catalog.clone(),
        }
    }

    fn ops(store: &Store, account: AccountId) -> Vec<Op> {
        store
            .queue(account)
            .unwrap()
            .into_iter()
            .map(|q| q.op)
            .collect()
    }

    /// An entry synced to both accounts.
    fn synced_to_both(store: &Store, a: AccountId, b: AccountId) -> TimeEntry {
        let mut e = TimeEntry::started(at(9, 0));
        e.end = Some(at(10, 0));
        for acc in [a, b] {
            let mut t = SyncTarget::new(acc, SyncMode::Timer);
            t.remote = Some(RemoteRef::new(format!("r-{acc}")));
            t.state = SyncState::Synced;
            e.targets.push(t);
        }
        store.save_entry(&e).unwrap();
        e
    }

    #[test]
    fn local_only_saves_without_targets_or_queue() {
        let (store, a, _) = setup();
        let e = record_new(&store, None, TimeEntry::started(at(9, 0)), None).unwrap();
        assert_eq!(e.targets, Vec::new());
        assert_eq!(store.pending_count(a).unwrap(), 0);
        let stopped = record_stop(&store, None, e.id, at(10, 0), at(10, 0)).unwrap();
        assert_eq!(stopped.end, Some(at(10, 0)));
        record_delete(&store, None, e.id, at(11, 0)).unwrap();
        assert_eq!(store.entry(e.id).unwrap(), None);
    }

    #[test]
    fn start_and_stop_queue_in_order_with_matched_ids() {
        let (store, a, _) = setup();
        let catalog = Catalog {
            projects: vec![crate::model::Project {
                id: "p1".into(),
                name: "Website".into(),
                client_id: None,
                archived: false,
                color: None,
            }],
            ..Catalog::default()
        };
        let mut entry = TimeEntry::started(at(9, 0));
        entry.project = Some("website".into());
        let e = record_new(&store, Some(&current(a, &catalog)), entry, None).unwrap();
        assert_eq!(e.targets[0].project_id.as_deref(), Some("p1"));
        assert_eq!(e.targets[0].state, SyncState::Pending);
        record_stop(
            &store,
            Some(&current(a, &catalog)),
            e.id,
            at(10, 0),
            at(10, 0),
        )
        .unwrap();
        assert_eq!(ops(&store, a), [Op::Start, Op::Stop]);
    }

    #[test]
    fn starting_while_running_switches_in_order() {
        let (store, a, _) = setup();
        let c = Catalog::default();
        let first = record_new(
            &store,
            Some(&current(a, &c)),
            TimeEntry::started(at(9, 0)),
            None,
        )
        .unwrap();
        let second = record_start(
            &store,
            Some(&current(a, &c)),
            TimeEntry::started(at(10, 30)),
            None,
            at(10, 30),
        )
        .unwrap();
        assert_eq!(
            store.entry(first.id).unwrap().unwrap().end,
            Some(at(10, 30))
        );
        assert_eq!(
            store.running_entry().unwrap().map(|e| e.id),
            Some(second.id)
        );
        let queue = store.queue(a).unwrap();
        assert_eq!(
            queue.iter().map(|q| (q.op, q.entry_id)).collect::<Vec<_>>(),
            [
                (Op::Start, first.id),
                (Op::Stop, first.id),
                (Op::Start, second.id)
            ]
        );
    }

    #[test]
    fn second_running_entry_is_rejected() {
        let (store, a, _) = setup();
        let c = Catalog::default();
        let first = record_new(
            &store,
            Some(&current(a, &c)),
            TimeEntry::started(at(9, 0)),
            None,
        )
        .unwrap();
        let err = record_new(
            &store,
            Some(&current(a, &c)),
            TimeEntry::started(at(9, 5)),
            None,
        )
        .unwrap_err();
        assert!(matches!(err, ChangeError::AlreadyRunning(id) if id == first.id));
    }

    #[test]
    fn edit_syncs_to_current_and_marks_other_outdated() {
        let (store, a, b) = setup();
        let c = Catalog::default();
        let e = synced_to_both(&store, a, b);
        let mut after = e.clone();
        after.description = "changed".into();
        let saved = record_edit(&store, Some(&current(a, &c)), after, None, at(12, 0)).unwrap();
        assert_eq!(saved.target(a).unwrap().state, SyncState::Pending);
        assert_eq!(saved.target(b).unwrap().state, SyncState::Outdated);
        let queue = store.queue(a).unwrap();
        assert_eq!(queue.len(), 1);
        assert_eq!(queue[0].op, Op::Update);
        assert_eq!(queue[0].before.as_ref().unwrap().description, "");
        assert_eq!(store.pending_count(b).unwrap(), 0);
    }

    #[test]
    fn unchanged_edit_queues_nothing() {
        let (store, a, b) = setup();
        let e = synced_to_both(&store, a, b);
        record_edit(
            &store,
            Some(&current(a, &Catalog::default())),
            e.clone(),
            None,
            at(12, 0),
        )
        .unwrap();
        assert_eq!(store.pending_count(a).unwrap(), 0);
        assert_eq!(
            store.entry(e.id).unwrap().unwrap().target(b).unwrap().state,
            SyncState::Synced
        );
    }

    #[test]
    fn delete_hides_entry_and_keeps_tombstone_for_other_provider() {
        let (store, a, b) = setup();
        let e = synced_to_both(&store, a, b);
        record_delete(
            &store,
            Some(&current(a, &Catalog::default())),
            e.id,
            at(12, 0),
        )
        .unwrap();
        let range = crate::provider::DateRange::new(at(0, 0), at(23, 0));
        assert_eq!(store.entries_in(range).unwrap(), Vec::new());
        let tomb = store.entry(e.id).unwrap().unwrap();
        assert!(tomb.deleted);
        assert_eq!(tomb.target(b).unwrap().state, SyncState::PendingDelete);
        assert_eq!(ops(&store, a), [Op::Delete]);
    }

    #[test]
    fn switching_back_keeps_outdated_until_catch_up() {
        let (store, a, b) = setup();
        let c = Catalog::default();
        let e = synced_to_both(&store, a, b);
        let mut after = e.clone();
        after.description = "edited on A".into();
        record_edit(
            &store,
            Some(&current(a, &c)),
            after.clone(),
            None,
            at(12, 0),
        )
        .unwrap();
        // B becomes current: a later edit queues for B, A becomes outdated.
        after.description = "edited on B".into();
        let saved = record_edit(&store, Some(&current(b, &c)), after, None, at(13, 0)).unwrap();
        assert_eq!(saved.target(a).unwrap().state, SyncState::Outdated);
        assert_eq!(saved.target(b).unwrap().state, SyncState::Pending);
        assert_eq!(ops(&store, b), [Op::Update]);
    }

    #[test]
    fn repeated_edits_keep_one_update_with_the_first_before() {
        let (store, a, b) = setup();
        let c = Catalog::default();
        let e = synced_to_both(&store, a, b);
        for (i, desc) in ["one", "two", "three"].into_iter().enumerate() {
            let mut after = store.entry(e.id).unwrap().unwrap();
            after.description = desc.into();
            record_edit(
                &store,
                Some(&current(a, &c)),
                after,
                None,
                at(12, u32::try_from(i).unwrap()),
            )
            .unwrap();
        }
        let queue = store.queue(a).unwrap();
        assert_eq!(queue.len(), 1);
        assert_eq!(queue[0].op, Op::Update);
        assert_eq!(
            queue[0].before.as_ref().map(|b| b.description.as_str()),
            Some("")
        );
        assert_eq!(store.entry(e.id).unwrap().unwrap().description, "three");
        // While that update is being sent, a further edit queues its own.
        store.set_sending(a, &[queue[0].id]);
        let mut after = store.entry(e.id).unwrap().unwrap();
        after.description = "four".into();
        record_edit(&store, Some(&current(a, &c)), after, None, at(13, 0)).unwrap();
        let queue = store.queue(a).unwrap();
        assert_eq!(queue.len(), 2);
        assert_eq!(
            queue[1].before.as_ref().map(|b| b.description.as_str()),
            Some("three")
        );
    }

    #[test]
    fn mode_change_deletes_and_creates_again() {
        let (store, a, b) = setup();
        let c = Catalog::default();
        let e = synced_to_both(&store, a, b);
        // An unsent edit first: dropped, its before-state is what the provider has.
        let mut edited = e.clone();
        edited.description = "edited".into();
        record_edit(
            &store,
            Some(&current(a, &c)),
            edited.clone(),
            None,
            at(12, 0),
        )
        .unwrap();
        record_edit(
            &store,
            Some(&current(a, &c)),
            edited,
            Some(SyncMode::HourEntry),
            at(12, 5),
        )
        .unwrap();
        let queue = store.queue(a).unwrap();
        assert_eq!(
            queue.iter().map(|q| q.op).collect::<Vec<_>>(),
            [Op::Delete, Op::Create]
        );
        let deleted = queue[0].before.as_ref().unwrap();
        assert_eq!(deleted.description, "", "the provider's version is deleted");
        assert_eq!(deleted.target(a).unwrap().sync_mode, SyncMode::Timer);
        let saved = store.entry(e.id).unwrap().unwrap();
        let target = saved.target(a).unwrap();
        assert_eq!(
            (target.sync_mode, target.remote.is_some(), saved.id),
            (SyncMode::HourEntry, true, e.id),
            "the remote stays until the delete is confirmed"
        );
        // The same mode again changes nothing.
        record_edit(
            &store,
            Some(&current(a, &c)),
            saved,
            Some(SyncMode::HourEntry),
            at(12, 10),
        )
        .unwrap();
        assert_eq!(store.queue(a).unwrap().len(), 2);
    }

    #[test]
    fn edit_resumes_a_rejected_entry() {
        let (store, a, _) = setup();
        let c = Catalog::default();
        let mut entry = TimeEntry::started(at(9, 0));
        entry.end = Some(at(10, 0));
        let e = record_new(&store, Some(&current(a, &c)), entry, None).unwrap();
        let create = store.queue(a).unwrap()[0].id;
        store
            .fail_queue_item(create, "Project is required")
            .unwrap();
        let mut after = e.clone();
        after.project = Some("Web".into());
        record_edit(&store, Some(&current(a, &c)), after, None, at(11, 0)).unwrap();
        // The resumed create sends the edited values; no extra update.
        let queue = store.queue(a).unwrap();
        assert_eq!(
            queue.iter().map(|q| (q.op, q.failed)).collect::<Vec<_>>(),
            [(Op::Create, false)]
        );
    }

    #[test]
    fn delete_while_create_is_queued_keeps_target_until_sent() {
        let (store, a, _) = setup();
        let c = Catalog::default();
        let mut entry = TimeEntry::started(at(9, 0));
        entry.end = Some(at(10, 0));
        let e = record_new(&store, Some(&current(a, &c)), entry, None).unwrap();
        record_delete(&store, Some(&current(a, &c)), e.id, at(11, 0)).unwrap();
        // The create may already be on its way: the delete follows it.
        assert_eq!(ops(&store, a), [Op::Create, Op::Delete]);
        assert!(store.entry(e.id).unwrap().unwrap().deleted);
    }

    #[test]
    fn delete_of_never_synced_entry_purges_it() {
        let (store, a, _) = setup();
        let c = Catalog::default();
        let mut entry = TimeEntry::started(at(9, 0));
        entry.end = Some(at(10, 0));
        let e = record_new(&store, Some(&current(a, &c)), entry, None).unwrap();
        // Its create is gone (e.g. dropped by a foreign change): nothing remote.
        store.drop_ops(e.id, a).unwrap();
        record_delete(&store, Some(&current(a, &c)), e.id, at(11, 0)).unwrap();
        assert_eq!(store.entry(e.id).unwrap(), None);
        assert_eq!(store.pending_count(a).unwrap(), 0);
    }
}
