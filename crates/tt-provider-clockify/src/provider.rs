//! The Clockify [`Provider`]: every entry is a Clockify time entry, started
//! without `end` and stopped by setting it. The remote key is the time entry
//! id; `extra` keeps the entry's billable flag and tags, which Stint does not
//! edit but a full update must send back.
//!
//! The workspace picked at setup is saved as [`ORGANIZATION_KEY`] in the form
//! `{region}:{workspace id}` (region codes in [`crate::hosts`]); the region is
//! found at setup by trying the global host first, then the regional ones.

use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use jiff::{SignedDuration, Timestamp};
use reqwest::{Method, Url};
use serde_json::{Value, json};
use tt_core::model::{
    Activity, Catalog, Client as CatalogClient, EntryKind, Identity, ORGANIZATION_KEY,
    OrganizationChoice, Project, RemoteRef, SyncMode, SyncTarget, TimeEntry,
};
use tt_core::provider::{
    Capabilities, CredentialField, Credentials, DateRange, Provider, ProviderError, RemoteEntry,
    RequiredField, Result, SetupInfo, same_entry,
};

use crate::client::{Client, INVALID_KEY};
use crate::hosts::{GLOBAL, Hosts, REGIONS};
use crate::wire::{User, WireClient, WireEntry, WireProject, WireTask, Workspace};

pub const KIND: &str = "clockify";
pub const DISPLAY_NAME: &str = "Clockify";
/// Credential field key; the workspace is saved as [`ORGANIZATION_KEY`].
pub const API_KEY: &str = "api_key";
/// [`RemoteRef::extra`] keys.
pub const BILLABLE: &str = "billable";
pub const TAGS: &str = "tags";

/// Clockify's description limit.
const MAX_DESCRIPTION: usize = 3000;
/// Items per list request. Large pages keep the request count low: the free
/// plan allows 30 requests per hour per workspace.
const PAGE: usize = 1000;
/// Lists filter by start: they ask this much earlier, so entries started
/// before a range but overlapping it (including a running timer) are found.
const LOOKBACK: SignedDuration = SignedDuration::from_hours(24);

/// Time entry times: whole seconds, UTC.
fn wire_time(t: Timestamp) -> String {
    t.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// Credentials from the setup field.
pub fn credentials(api_key: &str) -> Credentials {
    Credentials::from([(API_KEY.to_owned(), api_key.to_owned())])
}

/// The saved workspace choice: `(region, workspace id)`. A bare id means the
/// global region.
pub fn parse_workspace(choice: &str) -> (&str, &str) {
    choice.split_once(':').unwrap_or((GLOBAL, choice))
}

/// The workspace choice for a region and workspace.
pub fn workspace_choice(region: &str, workspace: &str) -> String {
    format!("{region}:{workspace}")
}

fn region_name(region: &str) -> &str {
    REGIONS
        .iter()
        .find(|(code, _, _)| *code == region)
        .map_or(region, |(_, name, _)| name)
}

fn required_fields(w: &Workspace) -> Vec<RequiredField> {
    let Some(s) = &w.workspace_settings else {
        return Vec::new();
    };
    [
        (s.force_projects, RequiredField::Project),
        (s.force_tasks, RequiredField::Activity),
        (s.force_description, RequiredField::Description),
    ]
    .into_iter()
    .filter_map(|(on, f)| on.then_some(f))
    .collect()
}

/// The task Clockify gets: a task needs its project.
fn task_id(target: &SyncTarget) -> Option<&String> {
    target.project_id.as_ref().and(target.activity_id.as_ref())
}

/// The entry's id with what a full update must send back (billable, tags).
fn remote_ref(e: &WireEntry) -> RemoteRef {
    let mut remote = RemoteRef::new(&e.id);
    if e.billable {
        remote = remote.with(BILLABLE, "true");
    }
    if let Some(tags) = e.tag_ids.as_ref().filter(|t| !t.is_empty()) {
        remote = remote.with(TAGS, tags.join(","));
    }
    remote
}

/// The remote version of a Clockify entry; holidays and time off are not
/// Stint entries.
fn to_remote(e: WireEntry) -> Option<RemoteEntry> {
    let kind = match e.kind.as_deref() {
        None | Some("REGULAR") => EntryKind::Work,
        Some("BREAK") => EntryKind::Break { break_type: None },
        Some(_) => return None,
    };
    Some(RemoteEntry {
        remote: remote_ref(&e),
        sync_mode: SyncMode::Timer,
        kind,
        start: e.time_interval.start,
        end: e.time_interval.end,
        client_id: None,
        project_id: e.project_id,
        activity_id: e.task_id,
        description: e.description.unwrap_or_default(),
        deleted: false,
        modified_by: None,
        locked: e.is_locked,
    })
}

/// Start, end, project, task and description as Clockify fields, plus the
/// billable flag and tags (comma-separated) to keep.
fn body(entry: &TimeEntry, target: &SyncTarget, billable: bool, tags: Option<&str>) -> Value {
    let mut body = json!({
        "start": wire_time(entry.start),
        "projectId": target.project_id,
        "taskId": task_id(target),
        "description": entry.description,
    });
    if let Some(end) = entry.end {
        body["end"] = json!(wire_time(end));
    }
    if matches!(entry.kind, EntryKind::Break { .. }) {
        body["type"] = json!("BREAK");
    }
    if billable {
        body["billable"] = json!(true);
    }
    if let Some(tags) = tags {
        body["tagIds"] = json!(tags.split(',').collect::<Vec<_>>());
    }
    body
}

/// Clockify answers a deleted entry's id with this `400` (live, 2026-12).
const GONE_MESSAGE: &str = "doesn't belong to Workspace";

fn is_gone(e: &ProviderError) -> bool {
    match e {
        ProviderError::Rejected { status: 404, .. } => true,
        ProviderError::Rejected {
            status: 400,
            message,
        } => message.contains(GONE_MESSAGE),
        _ => false,
    }
}

pub struct Clockify {
    client: Client,
    hosts: Hosts,
    /// `(region, workspace id)` picked at setup.
    workspace: Option<(String, String)>,
    /// The key's user, read once.
    user: tokio::sync::OnceCell<User>,
    /// Workspace rules, read with the catalog and on verify.
    required: Mutex<Vec<RequiredField>>,
    /// Billable projects from the last catalog: new entries on them are
    /// billable, as in Clockify's apps (the API defaults to not billable).
    billable_projects: Mutex<HashSet<String>>,
    page_size: usize,
    /// Request keys of creates already sent once (a retry checks first
    /// whether the lost attempt succeeded).
    attempted: Mutex<HashSet<String>>,
}

impl Clockify {
    pub fn new(hosts: Hosts, credentials: &Credentials) -> Self {
        let get = |k: &str| {
            credentials
                .get(k)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        Self {
            client: Client::new(get(API_KEY).unwrap_or_default()),
            hosts,
            workspace: get(ORGANIZATION_KEY).map(|c| {
                let (region, id) = parse_workspace(&c);
                (region.to_owned(), id.to_owned())
            }),
            user: tokio::sync::OnceCell::new(),
            required: Mutex::default(),
            billable_projects: Mutex::default(),
            page_size: PAGE,
            attempted: Mutex::default(),
        }
    }

    /// Smaller pages (tests).
    #[must_use]
    pub fn with_page_size(mut self, n: usize) -> Self {
        self.page_size = n.max(1);
        self
    }

    /// Scales rate-limit waits (tests).
    #[must_use]
    pub fn with_retry_unit(mut self, unit: std::time::Duration) -> Self {
        self.client = self.client.with_retry_unit(unit);
        self
    }

    fn workspace(&self) -> Result<(&str, &str)> {
        self.workspace
            .as_ref()
            .map(|(r, w)| (r.as_str(), w.as_str()))
            .ok_or_else(|| {
                ProviderError::Auth("no Clockify workspace chosen; enter the API key again".into())
            })
    }

    /// The API base of the chosen workspace's region.
    fn base(&self) -> Result<&str> {
        let (region, _) = self.workspace()?;
        self.hosts.base(region).ok_or_else(|| {
            ProviderError::Auth(format!(
                "unknown Clockify region \"{region}\"; enter the API key again"
            ))
        })
    }

    async fn read_user(&self, base: &str) -> Result<User> {
        self.client
            .get("reading your profile", Client::url(base, "user", &[])?)
            .await
    }

    /// The key's user in the chosen workspace's region, read once.
    async fn user(&self) -> Result<&User> {
        let base = self.base()?;
        self.user.get_or_try_init(|| self.read_user(base)).await
    }

    fn ws_path(&self, rest: &str) -> Result<String> {
        let (_, ws) = self.workspace()?;
        Ok(if rest.is_empty() {
            format!("workspaces/{ws}")
        } else {
            format!("workspaces/{ws}/{rest}")
        })
    }

    /// `rest` under the chosen workspace.
    fn ws_url(&self, rest: &str, query: &[(&str, &str)]) -> Result<Url> {
        Client::url(self.base()?, &self.ws_path(rest)?, query)
    }

    fn entry_url(&self, remote: &RemoteRef) -> Result<Url> {
        self.ws_url(&format!("time-entries/{}", remote.key), &[])
    }

    /// Path of the user's time entries.
    async fn user_entries(&self) -> Result<String> {
        self.ws_path(&format!("user/{}/time-entries", self.user().await?.id))
    }

    async fn read_workspace(&self) -> Result<Workspace> {
        let w: Workspace = match self
            .client
            .get("reading the workspace", self.ws_url("", &[])?)
            .await
        {
            Err(ProviderError::Rejected {
                status: 403 | 404, ..
            }) => {
                return Err(ProviderError::Auth(
                    "this Clockify API key has no access to the chosen workspace".into(),
                ));
            }
            r => r?,
        };
        *self.required.lock().unwrap() = required_fields(&w);
        Ok(w)
    }

    /// The first region whose host accepts the key (global first), its API
    /// base and the key's user.
    async fn find_region(&self) -> Result<(&str, &str, User)> {
        for (region, base) in self.hosts.iter() {
            match self.read_user(base).await {
                Ok(user) => return Ok((region, base, user)),
                Err(ProviderError::Auth(_)) => {}
                Err(e) => return Err(e),
            }
        }
        Err(ProviderError::Auth(INVALID_KEY.into()))
    }

    /// Whether `target`'s operation was sent before (a retry). Marks it
    /// sent until [`Self::done`].
    fn retried(&self, target: &SyncTarget) -> bool {
        !target.request_key.is_empty()
            && !self
                .attempted
                .lock()
                .unwrap()
                .insert(target.request_key.clone())
    }

    /// Whether a new entry for `target` is billable: its project is.
    fn billable_default(&self, target: &SyncTarget) -> bool {
        target
            .project_id
            .as_ref()
            .is_some_and(|p| self.billable_projects.lock().unwrap().contains(p))
    }

    /// Forgets a create that succeeded (it is not retried).
    fn done(&self, target: &SyncTarget) {
        self.attempted.lock().unwrap().remove(&target.request_key);
    }

    /// The user's entries in `[from, to)` (by start or wholly inside: the
    /// docs do not say), all pages.
    async fn entries(&self, from: Timestamp, to: Timestamp) -> Result<Vec<WireEntry>> {
        let (start, end) = (wire_time(from), wire_time(to));
        let all: Vec<WireEntry> = self
            .client
            .get_all(
                "listing time entries",
                self.base()?,
                &self.user_entries().await?,
                &[("start", &start), ("end", &end)],
                self.page_size,
            )
            .await?;
        // Pages may shift while entries are added: drop repeats.
        let mut seen = HashSet::new();
        Ok(all
            .into_iter()
            .filter(|e| seen.insert(e.id.clone()))
            .collect())
    }

    /// An entry already at Clockify that matches `entry`, e.g. from an
    /// earlier attempt whose answer was lost.
    async fn existing(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<Option<RemoteRef>> {
        let found: Vec<WireEntry> = if entry.end.is_none() {
            // The user's running entry.
            let query = [("in-progress", "true"), ("page", "1"), ("page-size", "1")];
            let url = Client::url(self.base()?, &self.user_entries().await?, &query)?;
            self.client.get("reading the running timer", url).await?
        } else {
            let start = Timestamp::from_second(entry.start.as_second()).unwrap_or(entry.start);
            let end = entry.end.unwrap_or(start) + SignedDuration::from_secs(1);
            self.entries(start, end).await?
        };
        // Compared as sent: no task without a project.
        let sent = SyncTarget {
            activity_id: task_id(target).cloned(),
            ..target.clone()
        };
        Ok(found
            .into_iter()
            .filter_map(to_remote)
            .find(|r| same_entry(entry, &sent, r))
            .map(|r| r.remote))
    }

    /// Creates a running or completed entry; a retry adopts the entry its
    /// lost first attempt created.
    async fn post(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        if self.retried(target)
            && let Some(remote) = self.existing(entry, target).await?
        {
            self.done(target);
            return Ok(remote);
        }
        let op = if entry.end.is_none() {
            "starting a timer"
        } else {
            "creating a time entry"
        };
        let created: WireEntry = match self
            .client
            .call(
                op,
                Method::POST,
                self.ws_url("time-entries", &[])?,
                Some(&body(entry, target, self.billable_default(target), None)),
            )
            .await
        {
            Err(
                e @ ProviderError::Rejected {
                    status: 403 | 404, ..
                },
            ) => {
                // A lost workspace is the account's problem, not the entry's.
                self.read_workspace().await?;
                return Err(e);
            }
            r => r?,
        };
        self.done(target);
        Ok(remote_ref(&created))
    }

    /// Replaces the entry at `remote` with `entry` (Clockify updates are full
    /// replacements). One deleted at Clockify meanwhile is created again:
    /// local data wins.
    async fn put(
        &self,
        op: &str,
        entry: &TimeEntry,
        target: &SyncTarget,
        remote: RemoteRef,
    ) -> Result<RemoteRef> {
        let sent: Result<WireEntry> = self
            .client
            .call(
                op,
                Method::PUT,
                self.entry_url(&remote)?,
                Some(&body(
                    entry,
                    target,
                    remote.get(BILLABLE).is_some(),
                    remote.get(TAGS),
                )),
            )
            .await;
        match sent {
            Ok(updated) => Ok(remote_ref(&updated)),
            Err(e) if is_gone(&e) => {
                // The entry is gone, unless the whole workspace is.
                self.read_workspace().await?;
                let target = SyncTarget {
                    remote: None,
                    ..target.clone()
                };
                self.post(entry, &target).await
            }
            Err(e) => Err(e),
        }
    }
}

#[async_trait]
impl Provider for Clockify {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            sync_modes: vec![SyncMode::Timer],
            required_fields: self.required.lock().unwrap().clone(),
            // A full update cannot make a stopped entry run again.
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
                "Sign in to Clockify and open Profile settings (your avatar, top right).".into(),
                "Under API, choose Generate (or Manage API keys → Generate new) and copy the key."
                    .into(),
                "Paste it below. Stint finds your data region and lists your workspaces.".into(),
            ],
            credentials_url: Some("https://app.clockify.me/user/preferences#advanced".into()),
            fields: vec![CredentialField {
                key: API_KEY.into(),
                label: "API key".into(),
                secret: true,
            }],
        }
    }

    async fn verify(&self) -> Result<Identity> {
        if self.workspace.is_some() {
            let (user, w) = tokio::try_join!(self.user(), self.read_workspace())?;
            return Ok(Identity {
                person: user.name.clone(),
                organization: w.name,
                ..Identity::default()
            });
        }
        // Not chosen yet: find the key's region, then offer its workspaces.
        let (region, base, user) = self.find_region().await?;
        let workspaces: Vec<Workspace> = self
            .client
            .get(
                "listing your workspaces",
                Client::url(base, "workspaces", &[])?,
            )
            .await?;
        if workspaces.is_empty() {
            return Err(ProviderError::Rejected {
                status: 404,
                message: "this Clockify account has no workspace".into(),
            });
        }
        let suffix = if region == GLOBAL {
            String::new()
        } else {
            format!(" · {}", region_name(region))
        };
        Ok(Identity {
            person: user.name,
            organizations: workspaces
                .into_iter()
                .map(|w| OrganizationChoice {
                    id: workspace_choice(region, &w.id),
                    name: format!("{}{suffix}", w.name),
                    warnings: Vec::new(),
                })
                .collect(),
            ..Identity::default()
        })
    }

    async fn ping(&self) -> Result<()> {
        // The first check also fills the user cache.
        if self.user.get().is_none() {
            return self.user().await.map(drop);
        }
        self.read_user(self.base()?).await.map(drop)
    }

    async fn catalog(&self) -> Result<Catalog> {
        let (base, page) = (self.base()?, self.page_size);
        let (clients_path, projects_path) = (self.ws_path("clients")?, self.ws_path("projects")?);
        let (clients, mut projects, _): (Vec<WireClient>, Vec<WireProject>, _) = tokio::try_join!(
            self.client
                .get_all("listing clients", base, &clients_path, &[], page),
            // Hydrated projects carry their tasks: no request per project.
            self.client.get_all(
                "listing projects",
                base,
                &projects_path,
                &[("hydrated", "true")],
                page
            ),
            self.read_workspace(),
        )?;
        let mut activities = Vec::new();
        for p in &mut projects {
            let tasks: Vec<WireTask> = match p.tasks.take() {
                Some(t) => t,
                // Without them, active projects' tasks one project at a time.
                None if !p.archived => {
                    self.client
                        .get_all(
                            "listing tasks",
                            base,
                            &self.ws_path(&format!("projects/{}/tasks", p.id))?,
                            &[("is-active", "true")],
                            page,
                        )
                        .await?
                }
                None => Vec::new(),
            };
            activities.extend(tasks.into_iter().map(|t| Activity {
                archived: p.archived || !t.is_active(),
                id: t.id,
                name: t.name,
                project_id: Some(t.project_id.unwrap_or_else(|| p.id.clone())),
            }));
        }
        *self.billable_projects.lock().unwrap() = projects
            .iter()
            .filter(|p| p.billable)
            .map(|p| p.id.clone())
            .collect();
        Ok(Catalog {
            clients: clients
                .into_iter()
                .map(|c| CatalogClient {
                    id: c.id,
                    name: c.name,
                    archived: c.archived,
                })
                .collect(),
            projects: projects
                .into_iter()
                .map(|p| Project {
                    id: p.id,
                    name: p.name,
                    client_id: p.client_id.filter(|c| !c.is_empty()),
                    archived: p.archived,
                })
                .collect(),
            activities,
            break_types: Vec::new(),
        })
    }

    async fn start(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        self.post(entry, target).await
    }

    /// Sets the end of this entry by id, so a timer started elsewhere is
    /// never stopped by mistake.
    async fn stop(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        let remote = target
            .remote
            .clone()
            .ok_or(ProviderError::Unsupported("stop before start"))?;
        if entry.end.is_none() {
            return Err(ProviderError::Unsupported("stop without an end"));
        }
        self.put("stopping a timer", entry, target, remote).await
    }

    async fn create(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        self.post(entry, target).await
    }

    async fn update(
        &self,
        _before: &TimeEntry,
        after: &TimeEntry,
        target: &SyncTarget,
    ) -> Result<RemoteRef> {
        match target.remote.clone() {
            Some(remote) => {
                self.put("changing a time entry", after, target, remote)
                    .await
            }
            None => self.post(after, target).await,
        }
    }

    async fn delete(&self, _entry: &TimeEntry, target: &SyncTarget) -> Result<()> {
        let Some(remote) = &target.remote else {
            return Ok(());
        };
        match self
            .client
            .send(
                "deleting a time entry",
                Method::DELETE,
                self.entry_url(remote)?,
                None,
            )
            .await
        {
            Ok(_) => Ok(()),
            // Gone already, unless the whole workspace is (checked then).
            Err(e) if is_gone(&e) => self.read_workspace().await.map(drop),
            Err(e) => Err(e),
        }
    }

    async fn list(&self, range: DateRange) -> Result<Vec<RemoteEntry>> {
        // A timer running since before the lookback is not listed; pulls
        // cover recent days, so that needs a timer older than a day before
        // them, and an extra request per pull would cost more.
        Ok(self
            .entries(range.start - LOOKBACK, range.end)
            .await?
            .into_iter()
            .filter(|e| range.overlaps(e.time_interval.start, e.time_interval.end))
            .filter_map(to_remote)
            .collect())
    }

    /// Entries in a locked period cannot change: Clockify's version wins.
    fn is_foreign_change(&self, remote: &RemoteEntry) -> bool {
        remote.locked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_choice_round_trips() {
        assert_eq!(
            parse_workspace(&workspace_choice("euc1", "ws1")),
            ("euc1", "ws1")
        );
        assert_eq!(parse_workspace("ws1"), (GLOBAL, "ws1"));
    }

    #[test]
    fn body_keeps_billable_and_tags() {
        let mut e = TimeEntry::started("2026-11-30T08:00:00Z".parse().unwrap());
        e.description = "Design".into();
        let target = SyncTarget {
            activity_id: Some("t1".into()),
            ..SyncTarget::new(tt_core::model::AccountId::new(), SyncMode::Timer)
        };
        let b = body(&e, &target, false, None);
        assert_eq!(
            b,
            json!({"start": "2026-11-30T08:00:00Z", "projectId": null, "taskId": null, "description": "Design"}),
            "no end while running; no task without a project"
        );
        let b = body(&e, &target, true, Some("a,b"));
        assert_eq!(b["billable"], json!(true));
        assert_eq!(b["tagIds"], json!(["a", "b"]));
    }
}
