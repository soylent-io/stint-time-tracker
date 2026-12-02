//! Pushing queued operations to the current provider.
//!
//! Operations for one entry go out in insertion order: an operation waits while
//! an earlier one for the same entry is failed or backing off. Retryable errors
//! stop the batch (the next ones would most likely fail the same way); a
//! non-retryable error marks only that entry failed; an auth error stops the
//! batch and is reported (the worker marks the account). A rate limit defers
//! the operation until the quota resets without counting an attempt. An
//! operation whose attempt got no definite answer is marked in the queue, so
//! every later attempt (also after a restart) tells the provider to check first.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use jiff::Timestamp;

use super::backoff;
use crate::clock::Clock;
use crate::model::{AccountId, RemoteRef, SyncState, SyncTarget, TimeEntry};
use crate::provider::{ErrorClass, Provider, ProviderError};
use crate::store::{Op, QueueHead, QueueItem, Store, StoreError};

/// Outcome of one push batch.
#[derive(Debug, Default)]
pub struct PushReport {
    /// Operations the provider accepted.
    pub pushed: usize,
    /// Every provider call's error (`None` = success), in order, for
    /// connectivity tracking.
    pub outcomes: Vec<Option<ProviderError>>,
    /// The batch stopped on this retryable or auth error.
    pub stopped_on: Option<ProviderError>,
    /// Earliest time a deferred operation becomes due.
    pub next_due: Option<Timestamp>,
}

/// The next due operation, respecting per-entry order. A start also waits
/// for an earlier stop that is waiting to be retried: the stop may end the
/// entry the start switches from, and sent late it would end the new one.
fn next_due_head(queue: &[QueueHead], now: Timestamp) -> Option<i64> {
    let mut blocked = HashSet::new();
    let mut stop_waiting = false;
    queue
        .iter()
        .find(|q| {
            if blocked.contains(&q.entry_id) || (stop_waiting && q.op == Op::Start) {
                blocked.insert(q.entry_id);
                return false;
            }
            if q.failed || q.next_attempt_at > now {
                blocked.insert(q.entry_id);
                stop_waiting |= !q.failed && q.op == Op::Stop;
                return false;
            }
            true
        })
        .map(|q| q.id)
}

/// Earliest retry time of a deferred, not failed operation.
fn next_retry(queue: &[QueueHead], now: Timestamp) -> Option<Timestamp> {
    queue
        .iter()
        .filter(|q| !q.failed && q.next_attempt_at > now)
        .map(|q| q.next_attempt_at)
        .min()
}

enum Call {
    Ref(RemoteRef),
    /// Nothing sent: the entry runs locally for now (stays pending).
    Local,
    /// Deleted at the provider, or nothing to send there.
    Gone,
}

async fn send(
    provider: &dyn Provider,
    item: &QueueItem,
    entry: &TimeEntry,
) -> Result<Call, ProviderError> {
    let Some(mut target) = keyed_target(item, entry) else {
        return Ok(Call::Gone);
    };
    // A delete removes the record in the mode it was made in (a sync-mode
    // change queues it before the create in the new mode).
    if item.op == Op::Delete
        && let Some(old) = item.before.as_ref().and_then(|b| b.target(item.account_id))
    {
        target.sync_mode = old.sync_mode;
    }
    let target = &target;
    let has_remote = target.remote.is_some();
    let before = item.before.as_ref().unwrap_or(entry);
    let local_run = provider.runs_locally(target.sync_mode);
    Ok(match (item.op, has_remote) {
        // Nothing to send until the entry stops (the stop creates it).
        (Op::Start, _) if local_run => Call::Local,
        (Op::Create, _) | (Op::Update, false) if local_run && entry.is_running() => Call::Local,
        (Op::Start, _) => Call::Ref(provider.start(entry, target).await?),
        (Op::Create, _) => Call::Ref(provider.create(entry, target).await?),
        // A change to an entry the provider does not have yet creates it.
        (Op::Update, false) => Call::Ref(match Op::for_new(entry) {
            Op::Start => provider.start(entry, target).await?,
            _ => provider.create(entry, target).await?,
        }),
        // Without a remote yet (an entry that ran locally), the provider
        // decides what a stop means.
        (Op::Stop, _) => Call::Ref(provider.stop(entry, target).await?),
        (Op::Update, true) => Call::Ref(provider.update(before, entry, target).await?),
        (Op::Delete, false) => Call::Gone,
        (Op::Delete, true) => {
            provider.delete(before, target).await?;
            Call::Gone
        }
    })
}

/// Applies a successful call to the store.
fn apply_success(store: &Store, item: &QueueItem, call: Call) -> Result<(), StoreError> {
    store.tx(|s| {
        s.remove_queue_item(item.id)?;
        let Some(mut entry) = s.entry(item.entry_id)? else {
            return Ok(());
        };
        if matches!(call, Call::Local) {
            return Ok(());
        }
        if entry.deleted && matches!(call, Call::Gone) {
            entry.targets.retain(|t| t.account_id != item.account_id);
            if entry.targets.is_empty() {
                return s.purge_entry(entry.id);
            }
            return s.save_entry(&entry);
        }
        let more = s.has_ops(item.entry_id, item.account_id)?;
        if let Some(t) = entry.target_mut(item.account_id) {
            match call {
                Call::Ref(remote) => t.remote = Some(remote),
                // Removed at the provider (a sync-mode change creates it again).
                Call::Gone => t.remote = None,
                Call::Local => {}
            }
            if !more && !matches!(t.state, SyncState::Outdated | SyncState::PendingDelete) {
                t.state = SyncState::Synced;
            }
        }
        s.save_entry(&entry)
    })
}

/// Pushes due operations of `account` until the queue has nothing due or a
/// retryable/auth error stops the batch.
pub async fn push(
    store: &Arc<Mutex<Store>>,
    provider: &dyn Provider,
    account: AccountId,
    clock: &dyn Clock,
) -> Result<PushReport, StoreError> {
    let report = push_due(store, provider, account, clock).await;
    store.lock().unwrap().set_sending(account, &[]);
    report
}

async fn push_due(
    store: &Arc<Mutex<Store>>,
    provider: &dyn Provider,
    account: AccountId,
    clock: &dyn Clock,
) -> Result<PushReport, StoreError> {
    let mut report = PushReport::default();
    loop {
        let now = clock.now();
        let (item, entry, next) = {
            let s = store.lock().unwrap();
            // Re-read each time: commands may queue changes meanwhile.
            let heads = s.queue_heads(account)?;
            let Some(item) = next_due_head(&heads, now)
                .map(|id| s.queue_item(id))
                .transpose()?
                .flatten()
            else {
                report.next_due = next_retry(&heads, now);
                return Ok(report);
            };
            let entry = s.entry(item.entry_id)?;
            let next = match &entry {
                Some(e) => switch_partner(&s, provider, &heads, &item, e, now)?,
                None => None,
            };
            // Edits made while these are sent queue their own update.
            let mut sending = vec![item.id];
            sending.extend(next.as_ref().map(|p| p.next.id));
            s.set_sending(account, &sending);
            (item, entry, next)
        };
        // Queue rows go with their entry, so the entry exists.
        let Some(entry) = entry else { continue };
        if let Some(pair) = next {
            // A stop directly followed by a start at the same instant: one switch.
            let result = provider
                .switch(&entry, &pair.stopped, &pair.next_entry, &pair.started)
                .await;
            report.outcomes.push(result.as_ref().err().cloned());
            match result {
                Ok((stopped, started)) => {
                    let s = store.lock().unwrap();
                    report.pushed += 2;
                    apply_success(&s, &item, Call::Ref(stopped))?;
                    apply_success(&s, &pair.next, Call::Ref(started))?;
                }
                // A failed switch counts as the stop failing; the start follows later.
                Err(error) => {
                    if handle_failure(store, account, clock, &item, error, &mut report)? {
                        return Ok(report);
                    }
                }
            }
            continue;
        }
        let result = send(provider, &item, &entry).await;
        report.outcomes.push(result.as_ref().err().cloned());
        match result {
            Ok(call) => {
                report.pushed += 1;
                apply_success(&store.lock().unwrap(), &item, call)?;
            }
            Err(error) => {
                if handle_failure(store, account, clock, &item, error, &mut report)? {
                    return Ok(report);
                }
            }
        }
    }
}

/// Records a failed operation. Returns `true` when the batch must stop
/// (retryable or auth error).
fn handle_failure(
    store: &Arc<Mutex<Store>>,
    account: AccountId,
    clock: &dyn Clock,
    item: &QueueItem,
    error: ProviderError,
    report: &mut PushReport,
) -> Result<bool, StoreError> {
    tracing::warn!(op = ?item.op, entry = %item.entry_id, %error, "provider rejected a change");
    let s = store.lock().unwrap();
    match error.class() {
        ErrorClass::Retryable => {
            // Back off from when the request ended (it may have timed out). A
            // rate limit waits for the reset and is not the operation's
            // fault: no attempt counted.
            let now = clock.now();
            let (attempts, delay) = match error.rate_limit_wait() {
                Some(wait) => (item.attempts, wait.unsigned_abs()),
                None => (item.attempts + 1, backoff::random_delay(item.attempts + 1)),
            };
            s.defer_queue_item(
                item.id,
                attempts,
                now + delay,
                &error.to_string(),
                error.outcome_unknown(),
            )?;
            report.next_due = next_retry(&s.queue_heads(account)?, now);
            report.stopped_on = Some(error);
            Ok(true)
        }
        ErrorClass::NonRetryable => {
            s.fail_queue_item(item.id, error.message())?;
            s.set_target_state(
                item.entry_id,
                account,
                &SyncState::Failed {
                    error: error.message().to_owned(),
                },
            )?;
            Ok(false)
        }
        ErrorClass::Auth => {
            report.stopped_on = Some(error);
            Ok(true)
        }
    }
}

/// The entry's target for the operation's account, with a request key that
/// is stable across retries of this queued operation and different for any
/// other (the entry id keeps it unique even when queue ids restart in a new
/// database), and whether an earlier attempt's outcome is unknown.
fn keyed_target(item: &QueueItem, entry: &TimeEntry) -> Option<SyncTarget> {
    let target = entry.target(item.account_id)?;
    Some(SyncTarget {
        request_key: format!("{}:{}", entry.id, item.id),
        outcome_unknown: item.outcome_unknown,
        ..target.clone()
    })
}

/// A due stop directly followed in the queue by a start that begins when the
/// stopped entry ends: sent as one switch.
struct SwitchPair {
    next: QueueItem,
    next_entry: TimeEntry,
    stopped: SyncTarget,
    started: SyncTarget,
}

/// The start to pair with `item`, if the provider has a native switch and
/// both entries run at the provider.
fn switch_partner(
    s: &Store,
    provider: &dyn Provider,
    heads: &[QueueHead],
    item: &QueueItem,
    entry: &TimeEntry,
    now: Timestamp,
) -> Result<Option<SwitchPair>, StoreError> {
    if item.op != Op::Stop || !provider.has_switch() {
        return Ok(None);
    }
    let Some(head) = heads.iter().skip_while(|h| h.id != item.id).nth(1) else {
        return Ok(None);
    };
    if head.failed || head.next_attempt_at > now || head.entry_id == item.entry_id {
        return Ok(None);
    }
    let Some(next) = s.queue_item(head.id)?.filter(|n| n.op == Op::Start) else {
        return Ok(None);
    };
    let Some(next_entry) = s
        .entry(next.entry_id)?
        .filter(|n| entry.end == Some(n.start))
    else {
        return Ok(None);
    };
    let remote = |t: Option<SyncTarget>| t.filter(|t| !provider.runs_locally(t.sync_mode));
    let (Some(stopped), Some(started)) = (
        remote(keyed_target(item, entry)),
        remote(keyed_target(&next, &next_entry)),
    ) else {
        return Ok(None);
    };
    Ok(stopped.remote.is_some().then_some(SwitchPair {
        next,
        next_entry,
        stopped,
        started,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::TokioClock;
    use crate::model::{Catalog, SyncMode};
    use crate::store::tests::{account, at};
    use crate::sync::local::{self, Current};
    use crate::testing::FakeProvider;

    struct Env {
        store: Arc<Mutex<Store>>,
        account: AccountId,
        fake: FakeProvider,
        clock: TokioClock,
        catalog: Catalog,
    }

    impl Env {
        fn new() -> Self {
            Self::with_store(Store::open_in_memory().unwrap())
        }

        fn with_store(store: Store) -> Self {
            let a = account("Fake");
            store.insert_account(&a).unwrap();
            Self {
                store: Arc::new(Mutex::new(store)),
                account: a.id,
                fake: FakeProvider::new(),
                clock: TokioClock::starting_at(at(9, 0)),
                catalog: Catalog::default(),
            }
        }

        fn current(&self) -> Current {
            Current {
                account: self.account,
                default_mode: SyncMode::Timer,
                catalog: self.catalog.clone(),
            }
        }

        fn start(&self, description: &str) -> TimeEntry {
            let mut e = TimeEntry::started(self.clock.now());
            e.description = description.into();
            local::record_new(&self.store.lock().unwrap(), Some(&self.current()), e, None).unwrap()
        }

        fn stop(&self, e: &TimeEntry) {
            let now = self.clock.now();
            local::record_stop(
                &self.store.lock().unwrap(),
                Some(&self.current()),
                e.id,
                now,
                now,
            )
            .unwrap();
        }

        async fn push(&self) -> PushReport {
            push(&self.store, &self.fake, self.account, &self.clock)
                .await
                .unwrap()
        }

        fn state(&self, e: &TimeEntry) -> SyncState {
            self.store
                .lock()
                .unwrap()
                .entry(e.id)
                .unwrap()
                .unwrap()
                .target(self.account)
                .unwrap()
                .state
                .clone()
        }

        fn pending(&self) -> usize {
            self.store
                .lock()
                .unwrap()
                .pending_count(self.account)
                .unwrap()
        }
    }

    #[tokio::test(start_paused = true)]
    async fn start_and_stop_queued_offline_arrive_in_order() {
        let env = Env::new();
        env.fake.set_offline(true);
        let e = env.start("a");
        let report = env.push().await;
        assert!(
            report
                .stopped_on
                .as_ref()
                .is_some_and(ProviderError::is_network)
        );
        env.stop(&e);
        assert_eq!(env.state(&e), SyncState::Pending);

        env.fake.set_offline(false);
        // Still backing off: nothing is sent yet.
        let report = env.push().await;
        assert_eq!(report.pushed, 0);
        assert!(report.next_due.is_some());

        tokio::time::advance(std::time::Duration::from_secs(10)).await;
        env.fake.clear_calls();
        let report = env.push().await;
        assert_eq!(report.pushed, 2);
        assert_eq!(env.fake.methods(), ["start", "stop"]);
        assert_eq!(env.state(&e), SyncState::Synced);
        assert_eq!(env.pending(), 0);
    }

    /// A create whose answer was lost, retried after the app restarted (new
    /// store connection, new provider instance): the provider is told to check
    /// first and the entry exists once.
    #[tokio::test(start_paused = true)]
    async fn lost_create_is_adopted_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stint.db");
        let env = Env::with_store(Store::open(&path).unwrap());
        env.fake.state.lock().unwrap().server_ids = true;
        let e = env.start("a");
        env.fake
            .lose_next_answer("start", ProviderError::Network("timed out".into()));
        let report = env.push().await;
        assert!(
            report
                .stopped_on
                .as_ref()
                .is_some_and(ProviderError::is_network)
        );
        assert_eq!(
            env.fake.remote().len(),
            1,
            "the lost attempt was carried out"
        );

        // Restart: the store is reopened, the provider remembers nothing.
        let remote_state = std::mem::take(&mut env.fake.state.lock().unwrap().remote);
        let account = env.account;
        drop(env);
        let store = Store::open(&path).unwrap();
        let restarted = FakeProvider::new();
        {
            let mut s = restarted.state.lock().unwrap();
            s.server_ids = true;
            s.remote = remote_state;
        }
        let store = Arc::new(Mutex::new(store));
        store.lock().unwrap().make_due(account).unwrap();
        let clock = TokioClock::starting_at(at(9, 1));
        let report = push(&store, &restarted, account, &clock).await.unwrap();
        assert_eq!(report.pushed, 1);
        assert_eq!(restarted.state.lock().unwrap().outcome_unknown_seen, [true]);
        assert_eq!(restarted.remote().len(), 1, "no duplicate");
        let saved = store.lock().unwrap().entry(e.id).unwrap().unwrap();
        let target = saved.target(account).unwrap();
        assert_eq!(target.state, SyncState::Synced);
        assert_eq!(target.remote, Some(RemoteRef::new("s-1")));
    }

    #[tokio::test(start_paused = true)]
    async fn a_definite_answer_does_not_mark_the_outcome_unknown() {
        let env = Env::new();
        env.fake.state.lock().unwrap().server_ids = true;
        let e = env.start("a");
        env.fake
            .fail_next("start", ProviderError::from_status(409, "conflict"));
        env.push().await;
        env.store
            .lock()
            .unwrap()
            .retry_entry(e.id, env.account)
            .unwrap();
        env.push().await;
        assert_eq!(
            env.fake.state.lock().unwrap().outcome_unknown_seen,
            [false, false]
        );
        assert_eq!(env.state(&e), SyncState::Synced);
    }

    #[tokio::test(start_paused = true)]
    async fn unknown_outcome_survives_a_later_rate_limit() {
        let env = Env::new();
        env.fake.state.lock().unwrap().server_ids = true;
        env.start("a");
        env.fake
            .lose_next_answer("start", ProviderError::from_status(502, "bad gateway"));
        env.push().await;
        env.fake
            .fail_next("start", ProviderError::from_status(429, "slow down"));
        for _ in 0..2 {
            env.store.lock().unwrap().make_due(env.account).unwrap();
            env.push().await;
        }
        assert_eq!(
            env.fake.state.lock().unwrap().outcome_unknown_seen,
            [false, true, true]
        );
        assert_eq!(env.fake.remote().len(), 1);
        assert_eq!(env.pending(), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn rate_limit_defers_until_the_reset_without_an_attempt() {
        let env = Env::new();
        let e = env.start("a");
        let other = TimeEntry {
            end: Some(at(8, 30)),
            ..TimeEntry::started(at(8, 0))
        };
        local::record_new(
            &env.store.lock().unwrap(),
            Some(&env.current()),
            other,
            None,
        )
        .unwrap();
        env.fake.fail_next(
            "start",
            ProviderError::RateLimited {
                retry_after: Some(jiff::SignedDuration::from_mins(10)),
                message: "quota".into(),
            },
        );
        let report = env.push().await;
        assert!(matches!(
            report.stopped_on,
            Some(ProviderError::RateLimited { .. })
        ));
        assert_eq!(env.fake.methods(), ["start"], "the batch stops");
        assert_eq!(report.next_due, Some(at(9, 10)));
        let item = env.store.lock().unwrap().queue(env.account).unwrap()[0].clone();
        assert_eq!((item.entry_id, item.attempts), (e.id, 0));
        assert!(!item.outcome_unknown);
        assert_eq!(env.state(&e), SyncState::Pending);

        env.fake.fail_next(
            "start",
            ProviderError::RateLimited {
                retry_after: None,
                message: "quota".into(),
            },
        );
        env.store.lock().unwrap().make_due(env.account).unwrap();
        let report = env.push().await;
        assert_eq!(report.next_due, Some(at(9, 1)), "one minute by default");
    }

    #[tokio::test(start_paused = true)]
    async fn retryable_errors_back_off_exponentially() {
        let env = Env::new();
        env.fake.set_offline(true);
        env.start("a");
        let mut delays = Vec::new();
        for _ in 0..4 {
            let before = env.clock.now();
            let report = env.push().await;
            let due = report.next_due.unwrap();
            let wait = due - before;
            delays.push(wait.as_millis());
            tokio::time::advance(std::time::Duration::try_from(wait).unwrap()).await;
        }
        let expected = [5_000, 10_000, 20_000, 40_000];
        for (d, e) in delays.iter().zip(expected) {
            assert!(
                {
                    let d = f64::from(u32::try_from(*d).unwrap());
                    d >= 0.8 * f64::from(e) && d <= 1.2 * f64::from(e)
                },
                "{delays:?}"
            );
        }
    }

    #[tokio::test(start_paused = true)]
    async fn rejected_change_fails_only_that_entry() {
        let env = Env::new();
        let bad = env.start("bad");
        env.stop(&bad);
        let good = env.start("good");
        env.fake.fail_next(
            "start",
            ProviderError::from_status(422, "Project is required"),
        );
        let report = env.push().await;
        assert!(report.stopped_on.is_none());
        assert_eq!(
            env.state(&bad),
            SyncState::Failed {
                error: "Project is required".into()
            }
        );
        assert_eq!(env.state(&good), SyncState::Synced);
        // The bad entry's stop waits behind the failed start; no automatic retries.
        assert_eq!(env.fake.methods(), ["start", "start"]);
        env.fake.clear_calls();
        assert_eq!(env.push().await.pushed, 0);
        assert_eq!(env.fake.methods(), Vec::<&str>::new());

        // User retries: both go out in order.
        env.store
            .lock()
            .unwrap()
            .retry_entry(bad.id, env.account)
            .unwrap();
        assert_eq!(env.push().await.pushed, 2);
        assert_eq!(env.fake.methods(), ["start", "stop"]);
        assert_eq!(env.state(&bad), SyncState::Synced);
    }

    #[tokio::test(start_paused = true)]
    async fn auth_error_stops_the_batch() {
        let env = Env::new();
        env.start("a");
        env.fake
            .fail_next("start", ProviderError::Auth("token revoked".into()));
        let report = env.push().await;
        assert!(matches!(report.stopped_on, Some(ProviderError::Auth(_))));
        assert_eq!(env.pending(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn mode_change_keeps_the_entry_when_create_fails() {
        let env = Env::new();
        let e = env.start("a");
        env.stop(&e);
        env.push().await;
        env.fake.clear_calls();
        let saved = env.store.lock().unwrap().entry(e.id).unwrap().unwrap();
        local::record_edit(
            &env.store.lock().unwrap(),
            Some(&env.current()),
            saved.clone(),
            Some(SyncMode::HourEntry),
            env.clock.now(),
        )
        .unwrap();
        env.fake.fail_next(
            "create",
            ProviderError::Rejected {
                status: 400,
                message: "no hours".into(),
            },
        );
        env.push().await;
        assert_eq!(env.fake.methods(), ["delete", "create"]);
        assert_eq!(
            env.fake.remote(),
            std::collections::BTreeMap::new(),
            "old record gone"
        );
        assert_eq!(
            env.state(&e),
            SyncState::Failed {
                error: "no hours".into()
            }
        );
        let kept = env.store.lock().unwrap().entry(e.id).unwrap().unwrap();
        assert_eq!(
            (kept.start, kept.end, kept.description.as_str()),
            (saved.start, saved.end, "a")
        );
        // Retry creates it in the new mode.
        env.store
            .lock()
            .unwrap()
            .retry_entry(e.id, env.account)
            .unwrap();
        env.push().await;
        assert_eq!(env.fake.methods().last(), Some(&"create"));
        assert_eq!(env.state(&e), SyncState::Synced);
        let t = env.store.lock().unwrap().entry(e.id).unwrap().unwrap();
        assert_eq!(
            t.target(env.account).unwrap().sync_mode,
            SyncMode::HourEntry
        );
        assert_eq!(env.fake.remote().len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn delete_before_the_start_is_sent_removes_the_record() {
        let env = Env::new();
        let e = env.start("a");
        local::record_delete(
            &env.store.lock().unwrap(),
            Some(&env.current()),
            e.id,
            env.clock.now(),
        )
        .unwrap();
        env.push().await;
        assert_eq!(env.fake.methods(), ["start", "delete"]);
        assert_eq!(
            env.fake.remote(),
            std::collections::BTreeMap::new(),
            "nothing orphaned"
        );
        assert_eq!(env.store.lock().unwrap().entry(e.id).unwrap(), None);
    }

    #[tokio::test(start_paused = true)]
    async fn delete_removes_target_and_purges_tombstone() {
        let env = Env::new();
        let e = env.start("a");
        env.stop(&e);
        env.push().await;
        local::record_delete(
            &env.store.lock().unwrap(),
            Some(&env.current()),
            e.id,
            env.clock.now(),
        )
        .unwrap();
        env.push().await;
        assert_eq!(env.fake.methods().last(), Some(&"delete"));
        assert_eq!(env.fake.remote(), std::collections::BTreeMap::new());
        assert_eq!(env.store.lock().unwrap().entry(e.id).unwrap(), None);
    }

    #[tokio::test(start_paused = true)]
    async fn locally_running_mode_sends_nothing_until_stop() {
        let env = Env::new();
        env.fake.state.lock().unwrap().runs_locally = true;
        let e = env.start("hours");
        assert_eq!(env.push().await.pushed, 1);
        assert_eq!(env.fake.methods(), Vec::<&str>::new(), "no start sent");
        assert_eq!(
            env.state(&e),
            SyncState::Pending,
            "not synced while running"
        );
        env.stop(&e);
        env.push().await;
        assert_eq!(env.fake.methods(), ["stop"]);
        assert_eq!(env.state(&e), SyncState::Synced);
    }

    #[tokio::test(start_paused = true)]
    async fn switch_is_one_provider_call() {
        let env = Env::new();
        env.fake.state.lock().unwrap().native_switch = true;
        let a = env.start("A");
        env.push().await;
        env.fake.clear_calls();
        let b = {
            let mut e = TimeEntry::started(env.clock.now());
            e.description = "B".into();
            local::record_start(
                &env.store.lock().unwrap(),
                Some(&env.current()),
                e,
                None,
                env.clock.now(),
            )
            .unwrap()
        };
        assert_eq!(env.push().await.pushed, 2);
        assert_eq!(env.fake.methods(), ["switch"]);
        assert_eq!(env.state(&a), SyncState::Synced);
        assert_eq!(env.state(&b), SyncState::Synced);
        assert_eq!(env.pending(), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn default_switch_stops_then_starts() {
        let env = Env::new();
        let a = env.start("A");
        env.push().await;
        env.fake.clear_calls();
        let mut e = TimeEntry::started(env.clock.now());
        e.description = "B".into();
        local::record_start(
            &env.store.lock().unwrap(),
            Some(&env.current()),
            e,
            None,
            env.clock.now(),
        )
        .unwrap();
        env.push().await;
        assert_eq!(env.fake.methods(), ["stop", "start"]);
        assert_eq!(env.state(&a), SyncState::Synced);
    }

    #[test]
    fn next_item_respects_entry_order() {
        let e1 = crate::model::EntryId::new();
        let e2 = crate::model::EntryId::new();
        let item = |id, entry_id, failed, next_attempt_at| QueueHead {
            id,
            entry_id,
            op: Op::Update,
            next_attempt_at,
            failed,
        };
        let now = at(10, 0);
        let queue = [
            item(1, e1, false, at(11, 0)), // deferred
            item(2, e1, false, at(9, 0)),  // due, but behind 1
            item(3, e2, true, at(9, 0)),   // failed
            item(4, e2, false, at(9, 0)),  // behind failed 3
        ];
        assert_eq!(next_due_head(&queue, now), None);
        assert_eq!(next_retry(&queue, now), Some(at(11, 0)));
        assert_eq!(next_due_head(&queue, at(11, 0)), Some(1));
    }

    #[test]
    fn start_waits_for_a_stop_being_retried() {
        let (a, b, c) = (
            crate::model::EntryId::new(),
            crate::model::EntryId::new(),
            crate::model::EntryId::new(),
        );
        let head = |id, entry_id, op, failed, next_attempt_at| QueueHead {
            id,
            entry_id,
            op,
            next_attempt_at,
            failed,
        };
        let now = at(10, 0);
        let queue = [
            head(1, a, Op::Stop, false, at(11, 0)), // deferred stop
            head(2, b, Op::Start, false, at(9, 0)), // the switch's start
            head(3, b, Op::Stop, false, at(9, 0)),  // behind it
            head(4, c, Op::Update, false, at(9, 0)),
        ];
        assert_eq!(next_due_head(&queue, now), Some(4));
        // A failed stop no longer holds starts back.
        let queue = [
            head(1, a, Op::Stop, true, at(9, 0)),
            head(2, b, Op::Start, false, at(9, 0)),
        ];
        assert_eq!(next_due_head(&queue, now), Some(2));
    }
}
