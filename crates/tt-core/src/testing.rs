//! Test doubles: a scriptable fake provider. Enabled for this crate's tests and,
//! with the `test-support` feature, for other crates' tests.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;

use crate::model::{Catalog, Identity, RemoteRef, SyncTarget, TimeEntry};
use crate::provider::{
    Capabilities, CredentialField, DateRange, EntryChange, Provider, ProviderError, RemoteEntry,
    Result, SetupInfo, same_entry,
};

/// A recorded provider call: method name and entry description (or id).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub method: &'static str,
    pub entry: Option<String>,
}

#[derive(Default)]
#[allow(clippy::struct_excessive_bools)] // independent switches of a test double
pub struct FakeState {
    pub calls: Vec<Call>,
    /// Errors returned by the next calls of a method, in order.
    pub errors: BTreeMap<&'static str, VecDeque<ProviderError>>,
    /// Error returned by every call until cleared (e.g. offline).
    pub fail_all: Option<ProviderError>,
    pub remote: BTreeMap<String, RemoteEntry>,
    pub catalog: Catalog,
    pub identity: Identity,
    /// Remote keys whose changes count as foreign.
    pub foreign: Vec<String>,
    pub capabilities: Capabilities,
    pub impact: Vec<EntryChange>,
    /// Records one `switch` call instead of `stop` + `start`.
    pub native_switch: bool,
    /// Every sync mode runs locally until stop (like Jibble hour entries).
    pub runs_locally: bool,
    /// When set, `create` waits for this to be notified (an in-flight call).
    pub hold_create: Option<Arc<tokio::sync::Notify>>,
    /// When set, `list` takes its snapshot, then waits for this (a slow pull).
    pub hold_list: Option<Arc<tokio::sync::Notify>>,
    /// Ranges passed to `list`, in order.
    pub listed: Vec<DateRange>,
    /// No sync mode allows overlapping entries.
    pub no_overlap: bool,
    /// New entries get ids chosen by the "service" (`s-1`, `s-2` …) instead of
    /// ids derived from the entry, so a repeated create makes a duplicate,
    /// unless the target says the outcome is unknown: then a matching entry
    /// is adopted first.
    pub server_ids: bool,
    next_server_id: u32,
    /// Errors returned after the next calls of a method were carried out
    /// (a lost answer), in order.
    pub lost: BTreeMap<&'static str, VecDeque<ProviderError>>,
    /// `SyncTarget::outcome_unknown` of every `start`/`create` call, in order.
    pub outcome_unknown_seen: Vec<bool>,
}

/// Fake provider: records calls, returns scripted errors and keeps remote
/// entries in memory keyed by entry id.
#[derive(Clone, Default)]
pub struct FakeProvider {
    pub state: Arc<Mutex<FakeState>>,
}

impl FakeProvider {
    pub fn new() -> Self {
        let fake = Self::default();
        fake.state.lock().unwrap().identity = Identity {
            person: "Ada Lovelace".into(),
            organization: "Analytical Engines".into(),
            ..Identity::default()
        };
        fake
    }

    pub fn calls(&self) -> Vec<Call> {
        self.state.lock().unwrap().calls.clone()
    }

    /// Method names of the recorded calls.
    pub fn methods(&self) -> Vec<&'static str> {
        self.calls().into_iter().map(|c| c.method).collect()
    }

    pub fn clear_calls(&self) {
        self.state.lock().unwrap().calls.clear();
    }

    pub fn fail_next(&self, method: &'static str, error: ProviderError) {
        self.state
            .lock()
            .unwrap()
            .errors
            .entry(method)
            .or_default()
            .push_back(error);
    }

    /// The next call of `method` is carried out, but its answer is `error`.
    pub fn lose_next_answer(&self, method: &'static str, error: ProviderError) {
        self.state
            .lock()
            .unwrap()
            .lost
            .entry(method)
            .or_default()
            .push_back(error);
    }

    pub fn set_offline(&self, offline: bool) {
        self.state.lock().unwrap().fail_all =
            offline.then(|| ProviderError::Network("connection refused".into()));
    }

    pub fn set_catalog(&self, catalog: Catalog) {
        self.state.lock().unwrap().catalog = catalog;
    }

    pub fn remote(&self) -> BTreeMap<String, RemoteEntry> {
        self.state.lock().unwrap().remote.clone()
    }

    pub fn put_remote(&self, entry: RemoteEntry) {
        self.state
            .lock()
            .unwrap()
            .remote
            .insert(entry.remote.key.clone(), entry);
    }

    fn call(&self, method: &'static str, entry: Option<&TimeEntry>) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        s.calls.push(Call {
            method,
            entry: entry.map(|e| {
                if e.description.is_empty() {
                    e.id.to_string()
                } else {
                    e.description.clone()
                }
            }),
        });
        if let Some(e) = s.errors.get_mut(method).and_then(VecDeque::pop_front) {
            return Err(e);
        }
        s.fail_all.clone().map_or(Ok(()), Err)
    }

    fn store(&self, entry: &TimeEntry, target: &SyncTarget) -> RemoteRef {
        let remote = target.remote.clone().unwrap_or_else(|| {
            let mut s = self.state.lock().unwrap();
            if s.server_ids {
                s.next_server_id += 1;
                RemoteRef::new(format!("s-{}", s.next_server_id))
            } else {
                RemoteRef::new(format!("r-{}", entry.id))
            }
        });
        self.put_remote(RemoteEntry::from_local(entry, target, remote.clone()));
        remote
    }

    /// A new entry, as a service without client-chosen ids handles it: an
    /// attempt after a lost answer adopts the matching entry; the answer of
    /// this call may be lost after it was carried out.
    fn add(
        &self,
        method: &'static str,
        entry: &TimeEntry,
        target: &SyncTarget,
    ) -> Result<RemoteRef> {
        self.state
            .lock()
            .unwrap()
            .outcome_unknown_seen
            .push(target.outcome_unknown);
        self.call(method, Some(entry))?;
        let existing = if target.remote.is_none() && target.outcome_unknown {
            self.remote()
                .into_values()
                .find(|r| !r.deleted && same_entry(entry, target, r))
        } else {
            None
        };
        let remote = match existing {
            Some(r) => r.remote,
            None => self.store(entry, target),
        };
        let lost = self
            .state
            .lock()
            .unwrap()
            .lost
            .get_mut(method)
            .and_then(VecDeque::pop_front);
        lost.map_or(Ok(remote), Err)
    }
}

#[async_trait]
impl Provider for FakeProvider {
    fn capabilities(&self) -> Capabilities {
        self.state.lock().unwrap().capabilities.clone()
    }

    fn setup_info(&self) -> SetupInfo {
        SetupInfo {
            display_name: "Fake".into(),
            steps: vec![
                "Open the fake admin page.".into(),
                "Create an API key.".into(),
            ],
            credentials_url: Some("https://fake.example/keys".into()),
            fields: vec![CredentialField {
                key: "api_key".into(),
                label: "API key".into(),
                secret: true,
                url: false,
            }],
        }
    }

    async fn verify(&self) -> Result<Identity> {
        self.call("verify", None)?;
        Ok(self.state.lock().unwrap().identity.clone())
    }

    async fn ping(&self) -> Result<()> {
        self.call("ping", None)
    }

    async fn catalog(&self) -> Result<Catalog> {
        self.call("catalog", None)?;
        Ok(self.state.lock().unwrap().catalog.clone())
    }

    async fn start(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        self.add("start", entry, target)
    }

    async fn stop(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        self.call("stop", Some(entry))?;
        Ok(self.store(entry, target))
    }

    fn has_switch(&self) -> bool {
        self.state.lock().unwrap().native_switch
    }

    async fn switch(
        &self,
        stopped: &TimeEntry,
        stopped_target: &SyncTarget,
        started: &TimeEntry,
        started_target: &SyncTarget,
    ) -> Result<(RemoteRef, RemoteRef)> {
        self.call("switch", Some(started))?;
        Ok((
            self.store(stopped, stopped_target),
            self.store(started, started_target),
        ))
    }

    async fn create(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        let hold = self.state.lock().unwrap().hold_create.clone();
        if let Some(gate) = hold {
            gate.notified().await;
        }
        self.add("create", entry, target)
    }

    async fn update(
        &self,
        _before: &TimeEntry,
        after: &TimeEntry,
        target: &SyncTarget,
    ) -> Result<RemoteRef> {
        self.call("update", Some(after))?;
        Ok(self.store(after, target))
    }

    async fn delete(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<()> {
        self.call("delete", Some(entry))?;
        if let Some(remote) = &target.remote {
            self.state.lock().unwrap().remote.remove(&remote.key);
        }
        Ok(())
    }

    async fn list(&self, range: DateRange) -> Result<Vec<RemoteEntry>> {
        self.call("list", None)?;
        let (entries, hold) = {
            let mut s = self.state.lock().unwrap();
            s.listed.push(range);
            let entries: Vec<_> = s
                .remote
                .values()
                .filter(|e| range.overlaps(e.start, e.end))
                .cloned()
                .collect();
            (entries, s.hold_list.clone())
        };
        if let Some(gate) = hold {
            gate.notified().await;
        }
        Ok(entries)
    }

    fn edit_impact(&self, _: &TimeEntry, _: &TimeEntry, _: &[TimeEntry]) -> Vec<EntryChange> {
        self.state.lock().unwrap().impact.clone()
    }

    fn allows_overlap(&self, _mode: crate::model::SyncMode) -> bool {
        !self.state.lock().unwrap().no_overlap
    }

    fn runs_locally(&self, _mode: crate::model::SyncMode) -> bool {
        self.state.lock().unwrap().runs_locally
    }

    fn is_foreign_change(&self, remote: &RemoteEntry) -> bool {
        self.state
            .lock()
            .unwrap()
            .foreign
            .contains(&remote.remote.key)
    }
}
