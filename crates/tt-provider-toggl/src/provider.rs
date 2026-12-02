//! The Toggl Track [`Provider`]: every entry is a Toggl time entry in the
//! workspace picked at setup, started with `duration: -1` and stopped by
//! setting `stop`. The remote key is the time entry id.

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use jiff::{SignedDuration, Timestamp};
use reqwest::Method;
use serde_json::{Value, json};
use tt_core::clock::{SharedClock, SystemClock};
use tt_core::model::{
    Activity, Catalog, Client as CatalogClient, EntryKind, Identity, ORGANIZATION_KEY,
    OrganizationChoice, Project, RemoteRef, SyncMode, SyncTarget, TimeEntry,
};
use tt_core::provider::{
    Capabilities, CredentialField, Credentials, DateRange, Provider, ProviderError, RemoteEntry,
    Result, SetupInfo,
};

use crate::client::{API_BASE, Client, Priority};
use crate::wire::{Current, Me, TaskPage, WireClient, WireEntry, WireProject, Workspace};

pub const KIND: &str = "toggl";
pub const DISPLAY_NAME: &str = "Toggl Track";
/// Credential field key; the workspace id is saved as [`ORGANIZATION_KEY`].
pub const TOKEN: &str = "token";
pub const PROFILE_URL: &str = "https://track.toggl.com/profile";
/// Identifies Stint on created entries (Toggl requires it).
pub const CREATED_WITH: &str = "Stint";

/// Toggl's description limit (assumed, see `API_NOTES.md`).
const MAX_DESCRIPTION: usize = 3000;
/// Toggl returns at most this many time entries per list request.
const LIST_LIMIT: usize = 1000;
/// Projects and tasks per page (Toggl's maximum for projects).
const PER_PAGE: usize = 200;
/// Toggl filters lists by start only; entries that started this long before
/// a range are fetched too, so ones overlapping its start are found.
const LOOKBACK: SignedDuration = SignedDuration::from_hours(24);
/// How long a workspace without tasks is not asked for them again.
const NO_TASKS_RECHECK: SignedDuration = SignedDuration::from_hours(24);

/// Time entry times: whole seconds, UTC.
fn wire_time(t: Timestamp) -> String {
    t.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// `t` as Toggl stores it (whole seconds).
fn whole_seconds(t: Timestamp) -> Timestamp {
    Timestamp::from_second(t.as_second()).unwrap_or(t)
}

/// Credentials from the setup field.
pub fn credentials(token: &str) -> Credentials {
    Credentials::from([(TOKEN.to_owned(), token.to_owned())])
}

/// A catalog id as Toggl's number.
fn number(id: Option<&String>, what: &str) -> Result<Option<u64>> {
    id.map(|s| {
        s.parse().map_err(|_| ProviderError::Rejected {
            status: 400,
            message: format!("not a Toggl {what} id: {s}"),
        })
    })
    .transpose()
}

fn to_remote(e: WireEntry) -> RemoteEntry {
    RemoteEntry {
        remote: RemoteRef::new(e.id.to_string()),
        sync_mode: SyncMode::Timer,
        kind: EntryKind::Work,
        start: e.start,
        end: e.end(),
        client_id: None,
        project_id: e.project_id.map(|id| id.to_string()),
        activity_id: e.task_id.map(|id| id.to_string()),
        deleted: e.server_deleted_at.is_some(),
        description: e.description.unwrap_or_default(),
        modified_by: None,
        locked: false,
    }
}

/// A 404 for the time entry: deleted in Toggl meanwhile.
fn is_gone(e: &ProviderError) -> bool {
    matches!(e, ProviderError::Rejected { status: 404, .. })
}

/// The answer may have been lost: a retry must check before writing again.
fn outcome_unknown(e: &ProviderError) -> bool {
    matches!(
        e,
        ProviderError::Network(_)
            | ProviderError::Service {
                status: 500..=599,
                ..
            }
    )
}

fn without_remote(target: &SyncTarget) -> SyncTarget {
    SyncTarget {
        remote: None,
        ..target.clone()
    }
}

pub struct Toggl {
    client: Client,
    /// Workspace id picked at setup, as stored.
    workspace: Option<String>,
    /// The workspace may have tasks: unknown counts as yes, so entries with
    /// a task stay editable until [`Provider::catalog`] knows better.
    tasks: AtomicBool,
    /// Toggl refused tasks (plan): not asked again before this time.
    no_tasks_until: Mutex<Option<Timestamp>>,
    /// Request keys of writes whose answer was lost.
    uncertain: Mutex<HashSet<String>>,
}

impl Toggl {
    pub fn new(credentials: &Credentials) -> Self {
        Self::with_base(API_BASE, credentials, std::sync::Arc::new(SystemClock))
    }

    /// A provider for another API root and clock (tests).
    pub fn with_base(base: &str, credentials: &Credentials, clock: SharedClock) -> Self {
        let get = |k: &str| {
            credentials
                .get(k)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        Self {
            client: Client::new(base, get(TOKEN).unwrap_or_default(), clock),
            workspace: get(ORGANIZATION_KEY),
            tasks: AtomicBool::new(true),
            no_tasks_until: Mutex::default(),
            uncertain: Mutex::default(),
        }
    }

    pub fn client(&self) -> &Client {
        &self.client
    }

    fn workspace(&self) -> Result<u64> {
        let Some(ws) = &self.workspace else {
            return Err(ProviderError::Auth(
                "no Toggl workspace chosen; enter the credentials again".into(),
            ));
        };
        ws.parse().map_err(|_| {
            ProviderError::Auth(
                "the chosen Toggl workspace is not valid; enter the credentials again".into(),
            )
        })
    }

    fn ws_path(&self, rest: &str) -> Result<String> {
        Ok(format!("workspaces/{}/{rest}", self.workspace()?))
    }

    fn entry_path(&self, remote: &RemoteRef) -> Result<String> {
        self.ws_path(&format!("time_entries/{}", remote.key))
    }

    async fn workspaces(&self) -> Result<Vec<Workspace>> {
        self.client
            .get(
                "reading your workspaces",
                Priority::Push,
                "me/workspaces",
                &[],
            )
            .await
    }

    /// Whether an earlier attempt of this write lost its answer.
    fn was_uncertain(&self, target: &SyncTarget) -> bool {
        !target.request_key.is_empty()
            && self.uncertain.lock().unwrap().contains(&target.request_key)
    }

    fn record(&self, target: &SyncTarget, result: &Result<RemoteRef>) {
        if target.request_key.is_empty() {
            return;
        }
        let mut uncertain = self.uncertain.lock().unwrap();
        match result {
            Err(e) if outcome_unknown(e) => {
                uncertain.insert(target.request_key.clone());
            }
            _ => {
                uncertain.remove(&target.request_key);
            }
        }
    }

    /// Project and task ids as Toggl numbers; a task only with a project.
    fn ids(target: &SyncTarget) -> Result<(Option<u64>, Option<u64>)> {
        let project = number(target.project_id.as_ref(), "project")?;
        let task = match project {
            Some(_) => number(target.activity_id.as_ref(), "task")?,
            None => None,
        };
        Ok((project, task))
    }

    /// Project, task and description as Toggl fields.
    fn fields(entry: &TimeEntry, target: &SyncTarget) -> Result<Value> {
        let (project, task) = Self::ids(target)?;
        Ok(json!({
            "description": entry.description,
            "project_id": project,
            "task_id": task,
        }))
    }

    /// Start, stop and duration: running entries have `duration: -1`.
    fn times(body: &mut Value, entry: &TimeEntry) {
        let start = whole_seconds(entry.start);
        body["start"] = json!(wire_time(start));
        if let Some(end) = entry.end.map(whole_seconds) {
            body["stop"] = json!(wire_time(end));
            body["duration"] = json!((end - start).as_secs().max(0));
        } else {
            body["stop"] = Value::Null;
            body["duration"] = json!(-1);
        }
    }

    async fn post(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        let ws = self.workspace()?;
        let mut body = Self::fields(entry, target)?;
        body["created_with"] = json!(CREATED_WITH);
        body["workspace_id"] = json!(ws);
        Self::times(&mut body, entry);
        let op = if entry.end.is_none() {
            "starting a timer"
        } else {
            "creating a time entry"
        };
        let created: WireEntry = self
            .client
            .call(
                op,
                Priority::Push,
                Method::POST,
                &self.ws_path("time_entries")?,
                &[],
                Some(&body),
            )
            .await?;
        Ok(RemoteRef::new(created.id.to_string()))
    }

    async fn current(&self, priority: Priority) -> Result<Option<WireEntry>> {
        match self
            .client
            .get::<Current>(
                "reading the running timer",
                priority,
                "me/time_entries/current",
                &[],
            )
            .await
        {
            Ok(current) => Ok(current.entry()),
            // Toggl's docs list 404 for "nothing running".
            Err(e) if is_gone(&e) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Own entries starting in `[start, end)`, all workspaces. Toggl returns
    /// at most 1000 per request, newest first, so a full answer moves the
    /// `end_date` cursor to the oldest start seen.
    async fn entries(
        &self,
        start: Timestamp,
        end: Timestamp,
        priority: Priority,
    ) -> Result<Vec<WireEntry>> {
        let start = wire_time(start);
        let mut cursor = end;
        let mut items: Vec<WireEntry> = Vec::new();
        let mut seen = HashSet::new();
        loop {
            let end = wire_time(cursor);
            let page: Vec<WireEntry> = self
                .client
                .get(
                    "listing time entries",
                    priority,
                    "me/time_entries",
                    &[("start_date", &start), ("end_date", &end)],
                )
                .await?;
            let full = page.len() >= LIST_LIMIT;
            let oldest = page.iter().map(|e| e.start).min();
            let before = items.len();
            items.extend(page.into_iter().filter(|e| seen.insert(e.id)));
            // Entries sharing the oldest start come again; stop when nothing is new.
            match oldest {
                Some(oldest) if full && items.len() > before => {
                    cursor = oldest + SignedDuration::from_secs(1);
                }
                _ => return Ok(items),
            }
        }
    }

    /// The entry in this workspace a lost answer may have created: same
    /// start, end, project, task and description.
    async fn existing(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<Option<RemoteRef>> {
        let ws = self.workspace()?;
        let start = whole_seconds(entry.start);
        let (project, task) = Self::ids(target)?;
        let found = if entry.end.is_none() {
            self.current(Priority::Push).await?.into_iter().collect()
        } else {
            self.entries(start, start + SignedDuration::from_secs(1), Priority::Push)
                .await?
        };
        Ok(found
            .into_iter()
            .find(|e| {
                e.workspace_id == ws
                    && e.server_deleted_at.is_none()
                    && e.start == start
                    && e.end() == entry.end.map(whole_seconds)
                    && e.project_id == project
                    && e.task_id == task
                    && e.description.as_deref().unwrap_or_default() == entry.description
            })
            .map(|e| RemoteRef::new(e.id.to_string())))
    }

    /// Creates the entry, checking first when an earlier attempt's answer was lost.
    async fn create_once(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        if self.was_uncertain(target)
            && let Some(found) = self.existing(entry, target).await?
        {
            return Ok(found);
        }
        self.post(entry, target).await
    }

    /// Replaces the entry's fields with `body`; one deleted in Toggl
    /// meanwhile is created again (local data wins).
    async fn put(
        &self,
        op: &str,
        entry: &TimeEntry,
        target: &SyncTarget,
        remote: RemoteRef,
        mut body: Value,
    ) -> Result<RemoteRef> {
        // Required in PUT bodies too (Toggl's reference).
        body["workspace_id"] = json!(self.workspace()?);
        let sent = self
            .client
            .send(
                op,
                Priority::Push,
                Method::PUT,
                &self.entry_path(&remote)?,
                &[],
                Some(&body),
            )
            .await;
        match sent {
            Ok(_) => Ok(remote),
            Err(e) if is_gone(&e) => self.create(entry, &without_remote(target)).await,
            Err(e) => Err(e),
        }
    }

    /// Every item of a paged list (`page`, `per_page`), until a short page.
    async fn paged<T: serde::de::DeserializeOwned>(
        &self,
        op: &str,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<Vec<T>> {
        let per_page = PER_PAGE.to_string();
        let mut items = Vec::new();
        for page in 1.. {
            let n = page.to_string();
            let mut q = query.to_vec();
            q.extend([("per_page", per_page.as_str()), ("page", n.as_str())]);
            let batch: Vec<T> = self.client.get(op, Priority::Pull, path, &q).await?;
            let more = batch.len() >= PER_PAGE;
            items.extend(batch);
            if !more {
                break;
            }
        }
        Ok(items)
    }

    /// The workspace's tasks; `None` when its plan has no tasks. A refusal is
    /// remembered for [`NO_TASKS_RECHECK`] (one request less per refresh).
    async fn tasks(&self, path: &str) -> Result<Option<Vec<crate::wire::WireTask>>> {
        let now = self.client.now();
        if self.no_tasks_until.lock().unwrap().is_some_and(|t| now < t) {
            return Ok(None);
        }
        let per_page = PER_PAGE.to_string();
        let mut items = Vec::new();
        for page in 1.. {
            let n = page.to_string();
            let q = [
                ("active", "both"),
                ("per_page", per_page.as_str()),
                ("page", n.as_str()),
            ];
            let batch: TaskPage = match self
                .client
                .get("listing tasks", Priority::Pull, path, &q)
                .await
            {
                Ok(p) => p,
                // Tasks are a paid feature.
                Err(ProviderError::Rejected {
                    status: status @ (402 | 403),
                    ..
                }) => {
                    tracing::info!(status, "Toggl workspace offers no tasks");
                    *self.no_tasks_until.lock().unwrap() = Some(now + NO_TASKS_RECHECK);
                    return Ok(None);
                }
                Err(e) => return Err(e),
            };
            let data = batch.data.unwrap_or_default();
            let empty = data.is_empty();
            items.extend(data);
            if empty || items.len() >= batch.total_count {
                break;
            }
        }
        Ok(Some(items))
    }
}

#[async_trait]
impl Provider for Toggl {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            sync_modes: vec![SyncMode::Timer],
            activities: self.tasks.load(Ordering::Relaxed),
            // Not confirmed that Toggl restarts a stopped entry.
            reopen: false,
            breaks: false,
            max_description_len: Some(MAX_DESCRIPTION),
            ..Capabilities::default()
        }
    }

    fn setup_info(&self) -> SetupInfo {
        SetupInfo {
            display_name: DISPLAY_NAME.into(),
            steps: vec![
                "In Toggl Track, open Profile settings (your avatar, bottom left).".into(),
                "Under \"API Token\", reveal the token and copy it.".into(),
                "Paste it here and press Verify. If you belong to several workspaces, pick the one to sync with.".into(),
            ],
            credentials_url: Some(PROFILE_URL.into()),
            fields: vec![CredentialField {
                key: TOKEN.into(),
                label: "API token".into(),
                secret: true,
            }],
        }
    }

    async fn verify(&self) -> Result<Identity> {
        let (me, mut workspaces) = tokio::try_join!(
            self.client
                .get::<Me>("reading your profile", Priority::Push, "me", &[]),
            self.workspaces()
        )?;
        if workspaces.is_empty() {
            return Err(ProviderError::Rejected {
                status: 404,
                message: "this Toggl account belongs to no workspace".into(),
            });
        }
        let person = me.fullname;
        if self.workspace.is_some() {
            let ws = self.workspace()?;
            let chosen = workspaces.iter().find(|w| w.id == ws).ok_or_else(|| {
                ProviderError::Auth(
                    "this Toggl account no longer belongs to the chosen workspace".into(),
                )
            })?;
            return Ok(Identity {
                person,
                organization: chosen.name.clone(),
                ..Identity::default()
            });
        }
        // Not chosen yet: setup offers every workspace, the default first.
        workspaces.sort_by_key(|w| Some(w.id) != me.default_workspace_id);
        Ok(Identity {
            person,
            organizations: workspaces
                .into_iter()
                .map(|w| OrganizationChoice {
                    id: w.id.to_string(),
                    name: w.name,
                    warnings: Vec::new(),
                })
                .collect(),
            ..Identity::default()
        })
    }

    async fn ping(&self) -> Result<()> {
        // Every request counts against the hourly quota. Push priority: a
        // check the user waits for must not fail on the pull reserve.
        if self.client.recently_reached() {
            return Ok(());
        }
        self.client
            .get::<serde::de::IgnoredAny>("reading your profile", Priority::Push, "me", &[])
            .await
            .map(|_| ())
    }

    async fn catalog(&self) -> Result<Catalog> {
        let (clients_path, projects_path, tasks_path) = (
            self.ws_path("clients")?,
            self.ws_path("projects")?,
            self.ws_path("tasks")?,
        );
        let (clients, projects, tasks) = tokio::try_join!(
            self.client.get::<Option<Vec<WireClient>>>(
                "listing clients",
                Priority::Pull,
                &clients_path,
                &[("status", "both")],
            ),
            self.paged::<WireProject>("listing projects", &projects_path, &[("active", "both")]),
            self.tasks(&tasks_path),
        )?;
        let tasks = tasks.filter(|t| !t.is_empty());
        self.tasks.store(tasks.is_some(), Ordering::Relaxed);
        let archived_project: std::collections::HashMap<u64, bool> =
            projects.iter().map(|p| (p.id, !p.active)).collect();
        Ok(Catalog {
            clients: clients
                .unwrap_or_default()
                .into_iter()
                .map(|c| CatalogClient {
                    id: c.id.to_string(),
                    name: c.name,
                    archived: c.archived,
                })
                .collect(),
            projects: projects
                .into_iter()
                .map(|p| Project {
                    id: p.id.to_string(),
                    name: p.name,
                    client_id: p.client_id.map(|c| c.to_string()),
                    archived: !p.active,
                })
                .collect(),
            activities: tasks
                .unwrap_or_default()
                .into_iter()
                .map(|t| Activity {
                    archived: !t.active
                        || archived_project.get(&t.project_id).copied().unwrap_or(true),
                    id: t.id.to_string(),
                    name: t.name,
                    project_id: Some(t.project_id.to_string()),
                })
                .collect(),
            break_types: Vec::new(),
        })
    }

    async fn start(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        self.create(entry, target).await
    }

    async fn stop(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        let remote = target
            .remote
            .clone()
            .ok_or(ProviderError::Unsupported("stop before start"))?;
        if entry.end.is_none() {
            return Err(ProviderError::Unsupported("stop without an end"));
        }
        // Stopping at the chosen end needs `stop`; Toggl's `/stop` stops now.
        let mut body = json!({});
        Self::times(&mut body, entry);
        self.put("stopping a timer", entry, target, remote, body)
            .await
    }

    async fn create(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        let result = self.create_once(entry, target).await;
        self.record(target, &result);
        result
    }

    async fn update(
        &self,
        _before: &TimeEntry,
        after: &TimeEntry,
        target: &SyncTarget,
    ) -> Result<RemoteRef> {
        let Some(remote) = target.remote.clone() else {
            return self.create(after, target).await;
        };
        let mut body = Self::fields(after, target)?;
        Self::times(&mut body, after);
        self.put("changing a time entry", after, target, remote, body)
            .await
    }

    async fn delete(&self, _entry: &TimeEntry, target: &SyncTarget) -> Result<()> {
        let Some(remote) = &target.remote else {
            return Ok(());
        };
        match self
            .client
            .send(
                "deleting a time entry",
                Priority::Push,
                Method::DELETE,
                &self.entry_path(remote)?,
                &[],
                None,
            )
            .await
        {
            Ok(_) => Ok(()),
            Err(e) if is_gone(&e) => Ok(()),
            Err(e) => Err(e),
        }
    }

    async fn list(&self, range: DateRange) -> Result<Vec<RemoteEntry>> {
        let ws = self.workspace()?;
        let entries = self
            .entries(range.start - LOOKBACK, range.end, Priority::Pull)
            .await?;
        Ok(entries
            .into_iter()
            .filter(|e| e.workspace_id == ws && range.overlaps(e.start, e.end()))
            .map(to_remote)
            .collect())
    }
}
