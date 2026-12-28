//! The solidtime [`Provider`]: every entry is a solidtime time entry, started
//! without `end` and stopped by setting it. The remote key is the time entry id.

use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use jiff::{SignedDuration, Timestamp};
use reqwest::{Method, Url};
use serde_json::{Value, json};
use tt_core::model::{
    Activity, Catalog, Client as CatalogClient, EntryKind, Identity, ORGANIZATION_KEY,
    OrganizationChoice, Project, RemoteRef, Rgb, SyncMode, SyncTarget, TimeEntry,
};
use tt_core::provider::{
    Capabilities, CredentialField, Credentials, DateRange, Provider, ProviderError, RemoteEntry,
    Result, SetupInfo, whole_seconds, wire_time,
};

use crate::client::{Client, Failure};
use crate::wire::{
    Data, EntryPage, Membership, User, WireClient, WireEntry, WireProject, WireTask,
};

pub const KIND: &str = "solidtime";
pub const DISPLAY_NAME: &str = "solidtime";
/// Credential field keys; the organization id is saved as [`ORGANIZATION_KEY`].
pub const SERVER: &str = "server";
pub const TOKEN: &str = "token";
pub const CLOUD_URL: &str = "https://app.solidtime.io";

/// solidtime's description limit.
const MAX_DESCRIPTION: usize = 5000;
/// Time entries per list request (solidtime's maximum).
const PAGE: usize = 500;
/// solidtime filters lists by start only; entries that started this long
/// before a range are fetched too, so ones overlapping its start are found.
const LOOKBACK: SignedDuration = SignedDuration::from_hours(24);
/// Error key when a timer already runs for the user (in any organization).
const STILL_RUNNING: &str = "time_entry_still_running";

/// Warnings about the credentials as typed (connect dialog): a plain-http
/// server on another computer would get the token unencrypted.
pub fn credential_warnings(credentials: &Credentials) -> Vec<String> {
    let server = credentials.get(SERVER).map_or("", String::as_str);
    tt_core::http::unencrypted_warnings(crate::client::api_base(server).as_ref())
}

/// Credentials from the setup fields.
pub fn credentials(server: &str, token: &str) -> Credentials {
    Credentials::from([
        (SERVER.to_owned(), server.to_owned()),
        (TOKEN.to_owned(), token.to_owned()),
    ])
}

/// Shown when the role limits what Stint can see.
fn role_warnings(role: &str) -> Vec<String> {
    (role == "employee")
        .then(|| "Your solidtime role is Employee: Stint syncs only your own time entries and offers only projects you are a member of or that are public.".to_owned())
        .into_iter()
        .collect()
}

fn choice(m: &Membership) -> OrganizationChoice {
    OrganizationChoice {
        id: m.organization.id.clone(),
        name: m.organization.name.clone(),
        warnings: role_warnings(&m.role),
    }
}

fn to_remote(e: WireEntry) -> RemoteEntry {
    RemoteEntry {
        remote: RemoteRef::new(e.id),
        sync_mode: SyncMode::Timer,
        kind: if e.kind.as_deref() == Some("break") {
            EntryKind::Break { break_type: None }
        } else {
            EntryKind::Work
        },
        start: e.start,
        end: e.end,
        client_id: None,
        project_id: e.project_id,
        activity_id: e.task_id,
        description: e.description.unwrap_or_default(),
        deleted: false,
        modified_by: None,
        locked: false,
    }
}

pub struct Solidtime {
    client: Client,
    /// Organization id picked at setup.
    organization: Option<String>,
    member: tokio::sync::OnceCell<Membership>,
    /// Project id → billable default, for new entries.
    billable: Mutex<HashMap<String, bool>>,
}

impl Solidtime {
    pub fn new(credentials: &Credentials) -> Self {
        let get = |k: &str| {
            credentials
                .get(k)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        Self {
            client: Client::new(
                &get(SERVER).unwrap_or_default(),
                get(TOKEN).unwrap_or_default(),
            ),
            organization: get(ORGANIZATION_KEY),
            member: tokio::sync::OnceCell::new(),
            billable: Mutex::default(),
        }
    }

    async fn memberships(&self) -> Result<Vec<Membership>> {
        let url = self.client.url("users/me/memberships", &[])?;
        Ok(self
            .client
            .get::<Data<Vec<Membership>>>("reading your organizations", url)
            .await?
            .data)
    }

    /// The membership for the organization picked at setup.
    fn pick<'a>(&self, memberships: &'a [Membership]) -> Result<&'a Membership> {
        let Some(org) = &self.organization else {
            return Err(ProviderError::Auth(
                "no solidtime organization chosen; enter the credentials again".into(),
            ));
        };
        memberships
            .iter()
            .find(|m| &m.organization.id == org)
            .ok_or_else(|| {
                ProviderError::Auth(
                    "this solidtime account is no longer a member of the chosen organization"
                        .into(),
                )
            })
    }

    /// The account's membership, fetched once.
    async fn membership(&self) -> Result<&Membership> {
        self.member
            .get_or_try_init(|| async { self.pick(&self.memberships().await?).cloned() })
            .await
    }

    /// `rest` under the account's organization.
    fn org_url(&self, m: &Membership, rest: &str, query: &[(&str, &str)]) -> Result<Url> {
        self.client.url(
            &format!("organizations/{}/{rest}", m.organization.id),
            query,
        )
    }

    fn entry_url(&self, m: &Membership, remote: &RemoteRef) -> Result<Url> {
        self.org_url(m, &format!("time-entries/{}", remote.key), &[])
    }

    /// Whether new entries in `project` are billable (the project's default;
    /// `false` when the project cannot be read).
    async fn billable(&self, m: &Membership, project: Option<&str>) -> Result<bool> {
        let Some(project) = project else {
            return Ok(false);
        };
        if let Some(b) = self.billable.lock().unwrap().get(project) {
            return Ok(*b);
        }
        let url = self.org_url(m, &format!("projects/{project}"), &[])?;
        let billable = match self
            .client
            .get::<Data<WireProject>>("reading a project", url)
            .await
        {
            Ok(p) => p.data.is_billable,
            Err(ProviderError::Rejected { .. }) => false,
            Err(e) => return Err(e),
        };
        self.billable
            .lock()
            .unwrap()
            .insert(project.to_owned(), billable);
        Ok(billable)
    }

    /// Project, task and description as solidtime fields.
    fn fields(entry: &TimeEntry, target: &SyncTarget) -> Value {
        json!({
            "project_id": target.project_id,
            "task_id": target.project_id.as_ref().and(target.activity_id.as_ref()),
            // solidtime trims strings.
            "description": entry.description.trim(),
        })
    }

    async fn post(
        &self,
        m: &Membership,
        entry: &TimeEntry,
        target: &SyncTarget,
    ) -> std::result::Result<String, Failure> {
        let mut body = Self::fields(entry, target);
        body["member_id"] = json!(m.id);
        body["start"] = json!(wire_time(entry.start));
        body["billable"] = json!(self.billable(m, target.project_id.as_deref()).await?);
        if let Some(end) = entry.end {
            body["end"] = json!(wire_time(end));
        }
        let op = if entry.end.is_none() {
            "starting a timer"
        } else {
            "creating a time entry"
        };
        let url = self.org_url(m, "time-entries", &[])?;
        let created: Data<WireEntry> = self.client.call(op, Method::POST, url, Some(&body)).await?;
        Ok(created.data.id)
    }

    async fn active(&self) -> Result<Option<WireEntry>> {
        let url = self.client.url("users/me/time-entries/active", &[])?;
        match self
            .client
            .get::<Data<WireEntry>>("reading the running timer", url)
            .await
        {
            Ok(d) => Ok(Some(d.data)),
            Err(ProviderError::Rejected { status: 404, .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Own entries starting in `[start, end)`, all pages. Pages move the
    /// `end` cursor to the oldest start seen (the list is newest first), so
    /// entries added meanwhile cannot shift later pages.
    async fn entries(
        &self,
        m: &Membership,
        start: Timestamp,
        end: Timestamp,
    ) -> Result<Vec<WireEntry>> {
        let start = wire_time(start);
        let limit = PAGE.to_string();
        let mut cursor = end;
        let mut items: Vec<WireEntry> = Vec::new();
        loop {
            let end = wire_time(cursor);
            let url = self.org_url(
                m,
                "time-entries",
                &[
                    ("member_id", &m.id),
                    ("start", &start),
                    ("end", &end),
                    ("limit", &limit),
                ],
            )?;
            let page: EntryPage = self.client.get("listing time entries", url).await?;
            // `total` counts this query's matches; more than one page holds means more.
            let full = page.meta.total > page.data.len();
            let before = items.len();
            for e in page.data {
                if !items.iter().any(|i| i.id == e.id) {
                    items.push(e);
                }
            }
            // Entries sharing the oldest start come again; stop when nothing is new.
            match items.iter().map(|e| e.start).min() {
                Some(oldest) if full && items.len() > before => {
                    cursor = oldest + SignedDuration::from_secs(1);
                }
                _ => return Ok(items),
            }
        }
    }

    /// A completed entry already at solidtime with the same times, e.g. from
    /// an earlier attempt whose answer was lost.
    async fn existing(
        &self,
        m: &Membership,
        entry: &TimeEntry,
        target: &SyncTarget,
    ) -> Result<Option<String>> {
        let start = whole_seconds(entry.start);
        let found = self
            .entries(m, start, start + SignedDuration::from_secs(1))
            .await?;
        Ok(found
            .into_iter()
            .find(|e| {
                e.start == start
                    && e.end == entry.end.map(whole_seconds)
                    && e.project_id == target.project_id
                    && e.task_id == target.project_id.as_ref().and(target.activity_id.clone())
                    && e.description.as_deref().unwrap_or_default() == entry.description.trim()
            })
            .map(|e| e.id))
    }
}

/// A 404 for the time entry itself (an unknown organization also answers 404).
fn is_entry_gone(e: &ProviderError) -> bool {
    matches!(e, ProviderError::Rejected { status: 404, message } if !message.contains("Organization"))
}

fn no_organization() -> ProviderError {
    ProviderError::Rejected {
        status: 404,
        message: "this solidtime account belongs to no organization".into(),
    }
}

#[async_trait]
impl Provider for Solidtime {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            sync_modes: vec![SyncMode::Timer],
            // solidtime refuses to restart a stopped entry.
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
                format!(
                    "Enter your solidtime server: {CLOUD_URL} for solidtime cloud, or your own server's address."
                ),
                "In solidtime, open Profile Settings (bottom left) and create an API token under \"Create API Token\".".into(),
                "Copy the token right away: solidtime shows it only once.".into(),
            ],
            credentials_url: Some(format!("{CLOUD_URL}/user/profile")),
            fields: vec![
                CredentialField {
                    key: SERVER.into(),
                    label: "Server URL".into(),
                    secret: false,
                    url: true,
                },
                CredentialField {
                    key: TOKEN.into(),
                    label: "API token".into(),
                    secret: true,
                    url: false,
                },
            ],
        }
    }

    async fn verify(&self) -> Result<Identity> {
        let (user, memberships) = tokio::try_join!(
            async {
                let url = self.client.url("users/me", &[])?;
                self.client
                    .get::<Data<User>>("reading your profile", url)
                    .await
            },
            self.memberships()
        )?;
        if memberships.is_empty() {
            return Err(no_organization());
        }
        let person = user.data.name;
        // Repeated next to Finish (the dialog shows it while typing too).
        let mut warnings = tt_core::http::unencrypted_warnings(self.client.base());
        if self.organization.is_some() {
            let m = self.pick(&memberships)?;
            warnings.extend(role_warnings(&m.role));
            return Ok(Identity {
                person,
                organization: m.organization.name.clone(),
                warnings,
                ..Identity::default()
            });
        }
        // Not chosen yet: setup offers every organization (preselects the only one).
        Ok(Identity {
            person,
            organizations: memberships.iter().map(choice).collect(),
            warnings,
            ..Identity::default()
        })
    }

    async fn ping(&self) -> Result<()> {
        let url = self.client.url("users/me", &[])?;
        self.client
            .get::<serde::de::IgnoredAny>("reading your profile", url)
            .await
            .map(|_| ())
    }

    async fn catalog(&self) -> Result<Catalog> {
        let m = self.membership().await?;
        let path = |rest: &str| format!("organizations/{}/{rest}", m.organization.id);
        let (clients_path, projects_path, tasks_path) =
            (path("clients"), path("projects"), path("tasks"));
        let all = [("archived", "all")];
        let (clients, projects, tasks): (Vec<WireClient>, Vec<WireProject>, Vec<WireTask>) = tokio::try_join!(
            self.client.get_all("listing clients", &clients_path, &all),
            self.client
                .get_all("listing projects", &projects_path, &all),
            self.client
                .get_all("listing tasks", &tasks_path, &[("done", "all")]),
        )?;
        self.billable
            .lock()
            .unwrap()
            .extend(projects.iter().map(|p| (p.id.clone(), p.is_billable)));
        let archived_project: HashMap<&str, bool> = projects
            .iter()
            .map(|p| (p.id.as_str(), p.is_archived))
            .collect();
        let activities = tasks
            .into_iter()
            .map(|t| Activity {
                archived: t.is_done
                    || archived_project
                        .get(t.project_id.as_str())
                        .copied()
                        .unwrap_or(true),
                id: t.id,
                name: t.name,
                project_id: Some(t.project_id),
            })
            .collect();
        Ok(Catalog {
            clients: clients
                .into_iter()
                .map(|c| CatalogClient {
                    id: c.id,
                    name: c.name,
                    archived: c.is_archived,
                    color: None,
                })
                .collect(),
            projects: projects
                .into_iter()
                .map(|p| Project {
                    id: p.id,
                    name: p.name,
                    client_id: p.client_id,
                    archived: p.is_archived,
                    color: p.color.as_deref().and_then(Rgb::parse),
                })
                .collect(),
            activities,
            break_types: Vec::new(),
        })
    }

    async fn start(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        let m = self.membership().await?;
        match self.post(m, entry, target).await {
            Ok(id) => Ok(RemoteRef::new(id)),
            Err(f) if f.key.as_deref() == Some(STILL_RUNNING) => {
                // A retry whose first attempt succeeded: the running timer is ours.
                match self.active().await? {
                    Some(a)
                        if a.organization_id == m.organization.id
                            && a.start == whole_seconds(entry.start) =>
                    {
                        Ok(RemoteRef::new(a.id))
                    }
                    Some(a) if a.organization_id != m.organization.id => {
                        Err(ProviderError::Rejected {
                            status: 400,
                            message: "a timer is running in another solidtime organization; stop it there first".into(),
                        })
                    }
                    _ => Err(ProviderError::Rejected {
                        status: 400,
                        message: "a timer started elsewhere is already running in solidtime; stop it there first".into(),
                    }),
                }
            }
            Err(f) => Err(f.error),
        }
    }

    async fn stop(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        let remote = target
            .remote
            .clone()
            .ok_or(ProviderError::Unsupported("stop before start"))?;
        let end = entry
            .end
            .ok_or(ProviderError::Unsupported("stop without an end"))?;
        let url = self.entry_url(self.membership().await?, &remote)?;
        let sent = self
            .client
            .send(
                "stopping a timer",
                Method::PUT,
                url,
                Some(&json!({"end": wire_time(end)})),
            )
            .await;
        match sent.map_err(ProviderError::from) {
            Ok(_) => Ok(remote),
            // Deleted in solidtime meanwhile: local data wins.
            Err(e) if is_entry_gone(&e) => self.create(entry, &target.without_remote()).await,
            Err(e) => Err(e),
        }
    }

    async fn create(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        if entry.end.is_none() {
            return self.start(entry, target).await;
        }
        let m = self.membership().await?;
        if let Some(id) = self.existing(m, entry, target).await? {
            return Ok(RemoteRef::new(id));
        }
        Ok(RemoteRef::new(self.post(m, entry, target).await?))
    }

    async fn update(
        &self,
        before: &TimeEntry,
        after: &TimeEntry,
        target: &SyncTarget,
    ) -> Result<RemoteRef> {
        let Some(remote) = target.remote.clone() else {
            return self.create(after, target).await;
        };
        let m = self.membership().await?;
        let mut body = Self::fields(after, target);
        body["start"] = json!(wire_time(after.start));
        body["end"] = json!(after.end.map(wire_time));
        let old_project = before
            .targets
            .iter()
            .find(|t| t.account_id == target.account_id)
            .and_then(|t| t.project_id.as_ref());
        if old_project != target.project_id.as_ref() {
            body["billable"] = json!(self.billable(m, target.project_id.as_deref()).await?);
        }
        let url = self.entry_url(m, &remote)?;
        let sent = self
            .client
            .send("changing a time entry", Method::PUT, url, Some(&body))
            .await;
        match sent.map_err(ProviderError::from) {
            Ok(_) => Ok(remote),
            // Deleted in solidtime meanwhile: local data wins.
            Err(e) if is_entry_gone(&e) => self.create(after, &target.without_remote()).await,
            Err(e) => Err(e),
        }
    }

    async fn delete(&self, _entry: &TimeEntry, target: &SyncTarget) -> Result<()> {
        let Some(remote) = &target.remote else {
            return Ok(());
        };
        let url = self.entry_url(self.membership().await?, remote)?;
        match self
            .client
            .send("deleting a time entry", Method::DELETE, url, None)
            .await
            .map_err(ProviderError::from)
        {
            Ok(_) => Ok(()),
            Err(e) if is_entry_gone(&e) => Ok(()),
            Err(e) => Err(e),
        }
    }

    async fn list(&self, range: DateRange) -> Result<Vec<RemoteEntry>> {
        let m = self.membership().await?;
        let mut entries = self.entries(m, range.start - LOOKBACK, range.end).await?;
        // A timer started before the lookback still overlaps the range. There
        // is at most one per user, so none is missing when one was listed.
        if !entries.iter().any(|e| e.end.is_none())
            && let Some(active) = self.active().await?
            && active.organization_id == m.organization.id
        {
            entries.push(active);
        }
        Ok(entries
            .into_iter()
            .filter(|e| range.overlaps(e.start, e.end))
            .map(to_remote)
            .collect())
    }

    /// solidtime stores descriptions trimmed.
    fn matches_local(&self, local: &TimeEntry, target: &SyncTarget, remote: &RemoteEntry) -> bool {
        let trimmed = TimeEntry {
            description: local.description.trim().to_owned(),
            ..local.clone()
        };
        tt_core::provider::same_entry(&trimmed, target, remote)
    }
}
