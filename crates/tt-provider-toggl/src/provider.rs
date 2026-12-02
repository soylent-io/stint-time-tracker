//! The Toggl 2.0 [`Provider`]: every entry is a Toggl time entry in the
//! workspace picked at setup, started with `tracking/start` and stopped by
//! setting its `duration`. The remote key is the time entry id.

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
    Result, SetupInfo, same_entry,
};

use crate::client::{API_BASE, Client, Priority};
use crate::wire::{
    Organization, Page, Settings, WireClient, WireEntry, WireProject, WireTask, Workspace,
};

pub const KIND: &str = "toggl";
pub const DISPLAY_NAME: &str = "Toggl";
/// Credential field key; the workspace is saved as [`ORGANIZATION_KEY`]
/// (`org:ws`).
pub const TOKEN: &str = "token";
pub const SETTINGS_URL: &str = "https://focus.toggl.com/settings";
/// Every entry Stint writes is work.
const ACTIVITY: &str = "activity";

/// Toggl's description limit (assumed, see `API_NOTES.md`).
const MAX_DESCRIPTION: usize = 3000;
/// Items per page (Toggl's maximum).
const PER_PAGE: usize = 100;
/// Entries that started this long before a range are fetched too, so ones
/// overlapping its start are found.
const LOOKBACK: SignedDuration = SignedDuration::from_hours(24);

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
fn number(id: Option<&str>, what: &str) -> Result<Option<u64>> {
    id.map(|s| {
        s.parse().map_err(|_| ProviderError::Rejected {
            status: 400,
            message: format!("not a Toggl {what} id: {s}"),
        })
    })
    .transpose()
}

/// Tracked work as a [`RemoteEntry`]; `None` for breaks, drafts and planned time.
fn to_remote(e: WireEntry) -> Option<RemoteEntry> {
    let start = e.start.filter(|_| e.is_work())?;
    Some(RemoteEntry {
        remote: RemoteRef::new(e.id.to_string()),
        sync_mode: SyncMode::Timer,
        kind: EntryKind::Work,
        end: e.end(),
        start,
        client_id: None,
        project_id: e.project_id.map(|id| id.to_string()),
        activity_id: e.task_id.map(|id| id.to_string()),
        deleted: e.deleted_at.is_some(),
        description: e.description.unwrap_or_default(),
        modified_by: None,
        locked: false,
    })
}

/// The stored workspace choice `org:ws`.
fn parse_choice(choice: &str) -> Option<(u64, u64)> {
    let (org, ws) = choice.split_once(':')?;
    Some((org.parse().ok()?, ws.parse().ok()?))
}

const NOT_CHOSEN: &str = "no Toggl workspace chosen; enter the credentials again";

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
    /// Organization and workspace ids picked at setup (stored as `org:ws`),
    /// else why there are none.
    workspace: std::result::Result<(u64, u64), &'static str>,
    /// The workspace may have project tasks: unknown counts as yes, so
    /// entries with a task stay editable until [`Provider::catalog`] knows
    /// better.
    tasks: AtomicBool,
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
            workspace: match get(ORGANIZATION_KEY) {
                None => Err(NOT_CHOSEN),
                Some(c) => parse_choice(&c)
                    .ok_or("the chosen Toggl workspace is not valid; enter the credentials again"),
            },
            tasks: AtomicBool::new(true),
            uncertain: Mutex::default(),
        }
    }

    pub fn client(&self) -> &Client {
        &self.client
    }

    /// Organization and workspace ids picked at setup.
    fn workspace(&self) -> Result<(u64, u64)> {
        self.workspace
            .map_err(|why| ProviderError::Auth(why.into()))
    }

    /// `organizations/{org}/workspaces/{ws}/{rest}`.
    fn ws_path(&self, rest: &str) -> Result<String> {
        let (org, ws) = self.workspace()?;
        Ok(format!("organizations/{org}/workspaces/{ws}/{rest}"))
    }

    fn entry_path(&self, remote: &RemoteRef) -> Result<String> {
        self.ws_path(&format!("time-entries/{}", remote.key))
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
        let project = number(target.project_id.as_deref(), "project")?;
        let task = if project.is_some() {
            number(target.activity_id.as_deref(), "task")?
        } else {
            None
        };
        Ok((project, task))
    }

    /// Project, task and description as Toggl fields.
    fn fields(entry: &TimeEntry, (project, task): (Option<u64>, Option<u64>)) -> Value {
        json!({
            "description": entry.description,
            "project_id": project,
            "task_id": task,
        })
    }

    /// `start`, and `duration` once stopped (a running entry has none).
    fn times(body: &mut Value, entry: &TimeEntry) {
        let start = whole_seconds(entry.start);
        body["start"] = json!(wire_time(start));
        if let Some(end) = entry.end.map(whole_seconds) {
            body["duration"] = json!((end - start).as_secs().max(0));
        }
    }

    /// Starts a timer (`tracking/start`, which stops one running in Toggl)
    /// or creates a completed entry, without its task or with it.
    async fn post(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        let ids = Self::ids(target)?;
        let mut body = Self::fields(entry, ids);
        body["type"] = json!(ACTIVITY);
        Self::times(&mut body, entry);
        let (op, path) = match (entry.end, ids.1) {
            (None, _) => ("starting a timer", self.ws_path("tracking/start")?),
            (Some(_), Some(task)) => (
                "creating a time entry",
                self.ws_path(&format!("tasks/{task}/time-entries"))?,
            ),
            (Some(_), None) => ("creating a time entry", self.ws_path("time-entries")?),
        };
        let created: WireEntry = self
            .client
            .call(op, Priority::Push, Method::POST, &path, &[], Some(&body))
            .await?;
        Ok(RemoteRef::new(created.id.to_string()))
    }

    /// The user's running entry in this workspace: 200 with it, 204 without.
    async fn current(&self, priority: Priority) -> Result<Option<WireEntry>> {
        self.client
            .get(
                "reading the running timer",
                priority,
                &self.ws_path("tracking/current")?,
                &[],
            )
            .await
    }

    /// Own entries of this workspace in `[start, end)`, every page.
    async fn entries(
        &self,
        start: Timestamp,
        end: Timestamp,
        priority: Priority,
    ) -> Result<Vec<WireEntry>> {
        let (from, to) = (wire_time(start), wire_time(end));
        self.paged(
            "listing time entries",
            priority,
            &self.ws_path("time-entries")?,
            &[
                ("date_from", &from),
                ("date_to", &to),
                ("include_taskless", "true"),
            ],
        )
        .await
    }

    /// The entry in this workspace a lost answer may have created.
    async fn existing(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<Option<RemoteRef>> {
        let start = whole_seconds(entry.start);
        let found = if entry.end.is_none() {
            self.current(Priority::Push).await?.into_iter().collect()
        } else {
            self.entries(start, start + SignedDuration::from_secs(1), Priority::Push)
                .await?
        };
        // Compared as sent: no task without a project.
        let sent = SyncTarget {
            activity_id: Self::ids(target)?.1.map(|t| t.to_string()),
            ..target.clone()
        };
        Ok(found
            .into_iter()
            .filter_map(to_remote)
            .find(|r| !r.deleted && same_entry(entry, &sent, r))
            .map(|r| r.remote))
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

    /// Changes the entry's fields in `body`; one deleted in Toggl meanwhile
    /// is created again (local data wins).
    async fn patch(
        &self,
        op: &str,
        entry: &TimeEntry,
        target: &SyncTarget,
        remote: RemoteRef,
        body: Value,
    ) -> Result<RemoteRef> {
        match self
            .client
            .send(
                op,
                Priority::Push,
                Method::PATCH,
                &self.entry_path(&remote)?,
                &[],
                Some(&body),
            )
            .await
        {
            Err(e) if is_gone(&e) => self.create(entry, &without_remote(target)).await,
            sent => sent.map(|_| remote),
        }
    }

    /// Every item of a paged list, until a short page or `total`.
    async fn paged<T: serde::de::DeserializeOwned>(
        &self,
        op: &str,
        priority: Priority,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<Vec<T>> {
        let per_page = PER_PAGE.to_string();
        let mut items = Vec::new();
        for page in 1.. {
            let n = page.to_string();
            let mut q = query.to_vec();
            q.extend([("per_page", per_page.as_str()), ("page", n.as_str())]);
            let batch: Page<T> = self.client.get(op, priority, path, &q).await?;
            let size = batch.size.unwrap_or(PER_PAGE);
            let short = batch.data.is_empty() || batch.data.len() < size;
            items.extend(batch.data);
            if short || batch.total.is_some_and(|t| items.len() >= t) {
                break;
            }
        }
        Ok(items)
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
                "In Toggl, open Profile settings and go to the API key section.".into(),
                "Generate a key (choose no expiry, or enter a new key here when it expires) and copy it: Toggl shows it only once.".into(),
                "Paste it here and press Verify. If you belong to several workspaces, pick the one to sync with.".into(),
            ],
            credentials_url: Some(SETTINGS_URL.into()),
            fields: vec![CredentialField {
                key: TOKEN.into(),
                label: "API key".into(),
                secret: true,
            }],
        }
    }

    async fn verify(&self) -> Result<Identity> {
        let (organizations, mut workspaces) = tokio::try_join!(
            self.client.get::<Vec<Organization>>(
                "reading your organizations",
                Priority::Push,
                "organizations",
                &[]
            ),
            self.client.get::<Vec<Workspace>>(
                "reading your workspaces",
                Priority::Push,
                "workspaces",
                &[]
            ),
        )?;
        if workspaces.is_empty() {
            return Err(ProviderError::Rejected {
                status: 404,
                message: "this Toggl account belongs to no workspace".into(),
            });
        }
        // No call returns the user's name: the identity names the
        // organization and the workspace.
        let org_name = |id: u64| {
            organizations
                .iter()
                .find(|o| o.id == id)
                .map_or_else(|| DISPLAY_NAME.into(), |o| o.name.clone())
        };
        if self.workspace != Err(NOT_CHOSEN) {
            let (org, ws) = self.workspace()?;
            let chosen = workspaces
                .iter()
                .find(|w| w.id == ws && w.organization_id == org)
                .ok_or_else(|| {
                    ProviderError::Auth(
                        "this Toggl account no longer belongs to the chosen workspace".into(),
                    )
                })?;
            return Ok(Identity {
                person: org_name(org),
                organization: chosen.name.clone(),
                ..Identity::default()
            });
        }
        // Not chosen yet: setup offers every workspace, the current one first
        // (the settings are read only when there is a choice to order).
        if workspaces.len() > 1 {
            let settings: Settings = self
                .client
                .get(
                    "reading your settings",
                    Priority::Push,
                    "users/me/settings",
                    &[],
                )
                .await?;
            workspaces.sort_by_key(|w| Some(w.id) != settings.current_workspace_id);
        }
        let first_org = workspaces[0].organization_id;
        let several_orgs = workspaces.iter().any(|w| w.organization_id != first_org);
        Ok(Identity {
            // With several organizations, each choice names its own.
            person: if several_orgs {
                DISPLAY_NAME.into()
            } else {
                org_name(first_org)
            },
            organizations: workspaces
                .iter()
                .map(|w| OrganizationChoice {
                    id: format!("{}:{}", w.organization_id, w.id),
                    name: if several_orgs {
                        format!("{} ({})", w.name, org_name(w.organization_id))
                    } else {
                        w.name.clone()
                    },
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
            .get::<serde::de::IgnoredAny>(
                "reading your settings",
                Priority::Push,
                "users/me/settings",
                &[],
            )
            .await
            .map(|_| ())
    }

    async fn catalog(&self) -> Result<Catalog> {
        let (_, ws) = self.workspace()?;
        let (clients_path, projects_path, tasks_path) = (
            format!("workspaces/{ws}/clients"),
            self.ws_path("projects")?,
            self.ws_path("tasks")?,
        );
        let (clients, projects, tasks) = tokio::try_join!(
            self.paged::<WireClient>("listing clients", Priority::Pull, &clients_path, &[]),
            // Empty filters list archived and completed projects too, so
            // old entries keep their names.
            self.paged::<WireProject>(
                "listing projects",
                Priority::Pull,
                &projects_path,
                &[("archived", ""), ("completed", "")],
            ),
            self.paged::<WireTask>(
                "listing tasks",
                Priority::Pull,
                &tasks_path,
                // Archived tasks and tasks of completed projects too, so old
                // entries keep their names.
                &[
                    ("disable_aggregations", "true"),
                    ("archived", ""),
                    ("include_project_completed", "true"),
                ],
            ),
        )?;
        let mut projects = projects;
        projects.retain(|p| !p.is_template);
        let active_projects: HashSet<u64> =
            projects.iter().filter(|p| p.active).map(|p| p.id).collect();
        // Only a project's tasks are activities (Stint scopes them to projects).
        let activities: Vec<Activity> = tasks
            .into_iter()
            .filter(|t| !t.is_template && t.deleted_at.is_none())
            .filter_map(|t| {
                let project = t.project_id?;
                Some(Activity {
                    archived: t.is_closed() || !active_projects.contains(&project),
                    id: t.id.to_string(),
                    name: t.name,
                    project_id: Some(project.to_string()),
                })
            })
            .collect();
        // Any project task, also a closed one: entries keep their task editable.
        self.tasks.store(!activities.is_empty(), Ordering::Relaxed);
        Ok(Catalog {
            clients: clients
                .into_iter()
                .map(|c| CatalogClient {
                    id: c.id.to_string(),
                    name: c.name,
                    archived: !c.active,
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
            activities,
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
        // `tracking/stop` stops whatever runs in Toggl; this stops this entry.
        let mut body = json!({});
        Self::times(&mut body, entry);
        self.patch("stopping a timer", entry, target, remote, body)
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
        let mut body = Self::fields(after, Self::ids(target)?);
        Self::times(&mut body, after);
        self.patch("changing a time entry", after, target, remote, body)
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
            Err(e) if !is_gone(&e) => Err(e),
            _ => Ok(()),
        }
    }

    async fn list(&self, range: DateRange) -> Result<Vec<RemoteEntry>> {
        let entries = self
            .entries(range.start - LOOKBACK, range.end, Priority::Pull)
            .await?;
        Ok(entries
            .into_iter()
            .filter_map(to_remote)
            .filter(|e| range.overlaps(e.start, e.end))
            .collect())
    }
}
