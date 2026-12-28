//! The Kimai [`Provider`]: every entry is a Kimai timesheet, started without
//! `end` and stopped by setting it. The remote key is the timesheet id.
//!
//! Kimai wants local date-times without offset in the user's Kimai time zone
//! (read from `/api/users/me` at verify and catalog refresh) and keeps whole
//! minutes, so Stint sends minutes rounded down and compares by minute.

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use reqwest::{Method, StatusCode, Url};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tt_core::http;
use tt_core::model::{
    Activity, Catalog, Client as CatalogClient, EntryKind, Identity, Project, RemoteRef, SyncMode,
    SyncTarget, TimeEntry,
};
use tt_core::provider::{
    Capabilities, CredentialField, Credentials, DateRange, Provider, ProviderError, RemoteEntry,
    RequiredField, Result, SetupInfo, same_entry,
};

use crate::client::{CHECK_URL, Client, PAGE, failure, parse, server_label};
use crate::time::{floor_minute, from_kimai, to_kimai};
use crate::wire::{Customer, Me, Timesheet, WireActivity, WireProject};

pub const KIND: &str = "kimai";
pub const DISPLAY_NAME: &str = "Kimai";
/// Credential field keys.
pub const SERVER: &str = "server";
pub const TOKEN: &str = "token";

/// Kimai filters timesheet lists by begin only; entries that began this long
/// before a range are fetched too, so ones overlapping its start are found.
const LOOKBACK: SignedDuration = SignedDuration::from_hours(24);
/// Added to an upper bound sent to the minute, so its whole minute counts.
const MINUTE_REST: SignedDuration = SignedDuration::from_secs(59);
/// Catalog `visible` filter values.
const VISIBLE: &str = "1";
const ALL: &str = "3";

/// Credentials from the setup fields.
pub fn credentials(server: &str, token: &str) -> Credentials {
    Credentials::from([
        (SERVER.to_owned(), server.to_owned()),
        (TOKEN.to_owned(), token.to_owned()),
    ])
}

/// A catalog id as Kimai's integer id.
fn kimai_id(id: Option<&str>, what: &'static str) -> Result<u64> {
    let id = id.ok_or_else(|| ProviderError::Rejected {
        status: 400,
        message: "Kimai needs a project and an activity for every entry".into(),
    })?;
    id.parse().map_err(|_| ProviderError::Rejected {
        status: 400,
        message: format!("{id:?} is not a Kimai {what} id"),
    })
}

/// Project, activity, description and times as Kimai fields.
fn fields(entry: &TimeEntry, target: &SyncTarget, tz: &TimeZone) -> Result<Value> {
    let mut body = json!({
        "project": kimai_id(target.project_id.as_deref(), "project")?,
        "activity": kimai_id(target.activity_id.as_deref(), "activity")?,
        "description": entry.description,
        "begin": to_kimai(entry.start, tz),
    });
    if let Some(end) = entry.end {
        body["end"] = json!(to_kimai(end, tz));
    }
    Ok(body)
}

/// The timesheet itself is gone (deleted in Kimai), not the whole API.
fn is_gone(e: &ProviderError) -> bool {
    matches!(e, ProviderError::Rejected { status: 404, message } if !message.contains(CHECK_URL))
}

fn timezone(me: &Me) -> Result<TimeZone> {
    let name = me.timezone.as_deref().map_or("", str::trim);
    if name.is_empty() {
        return Err(ProviderError::Rejected {
            status: 400,
            message: "Kimai did not report your time zone".into(),
        });
    }
    TimeZone::get(name).map_err(|_| ProviderError::Rejected {
        status: 400,
        message: format!(
            "Kimai's time zone {name:?} is unknown on {}",
            tt_core::os::Os::current().this_device()
        ),
    })
}

/// Warnings shown before saving; saving after seeing them confirms them.
fn connection_warnings(base: &Url) -> Vec<String> {
    http::unencrypted_warnings(Some(base))
}

/// Warnings about the credentials as typed (connect dialog).
pub fn credential_warnings(credentials: &Credentials) -> Vec<String> {
    let server = credentials.get(SERVER).map_or("", String::as_str);
    http::unencrypted_warnings(crate::client::api_base(server).as_ref())
}

pub struct Kimai {
    client: Client,
    /// The user's Kimai time zone, refreshed at verify and catalog refresh.
    tz: Mutex<Option<TimeZone>>,
    /// Running timesheets at the last warning about several, to warn once.
    running_warned: AtomicUsize,
}

impl Kimai {
    pub fn new(credentials: &Credentials) -> Self {
        let get = |k: &str| credentials.get(k).map_or("", |v| v.trim());
        Self {
            client: Client::new(get(SERVER), get(TOKEN)),
            tz: Mutex::default(),
            running_warned: AtomicUsize::new(0),
        }
    }

    /// The user's profile; refreshes the cached time zone.
    async fn me(&self) -> Result<(Me, TimeZone)> {
        let me: Me = self
            .client
            .get("reading your profile", self.client.url("users/me", &[])?)
            .await?;
        let tz = timezone(&me)?;
        *self.tz.lock().unwrap() = Some(tz.clone());
        Ok((me, tz))
    }

    /// The user's time zone, read once when not known yet.
    async fn tz(&self) -> Result<TimeZone> {
        let cached = self.tz.lock().unwrap().clone();
        match cached {
            Some(tz) => Ok(tz),
            None => Ok(self.me().await?.1),
        }
    }

    fn timesheet_url(&self, remote: &RemoteRef) -> Result<Url> {
        self.client.url(&format!("timesheets/{}", remote.key), &[])
    }

    /// Sends a timesheet write and returns the saved timesheet's id. Kimai
    /// answers an invalid timesheet form with 200 and the form errors, so a
    /// body without an id is a rejection.
    async fn write(&self, op: &str, method: Method, url: Url, body: &Value) -> Result<u64> {
        let (status, text) = self.client.send(op, method, url, Some(body)).await?;
        parse::<Value>(status, &text)?
            .get("id")
            .and_then(Value::as_u64)
            .ok_or_else(|| failure(op, StatusCode::BAD_REQUEST, None, &text))
    }

    /// Sends a `PATCH` for the timesheet; one deleted in Kimai meanwhile is created again
    /// from `entry` (local data wins).
    async fn patch(
        &self,
        op: &str,
        body: &Value,
        entry: &TimeEntry,
        target: &SyncTarget,
        remote: RemoteRef,
    ) -> Result<RemoteRef> {
        match self
            .write(op, Method::PATCH, self.timesheet_url(&remote)?, body)
            .await
        {
            Ok(_) => Ok(remote),
            Err(e) if is_gone(&e) => self.create(entry, &target.without_remote()).await,
            Err(e) => Err(e),
        }
    }

    /// Own timesheets beginning in `[from, to]` (Kimai filters by begin),
    /// `to`'s whole minute included (Kimai's bound is to the minute). Pages move the `end` cursor to the oldest begin seen (newest first),
    /// so timesheets added or deleted meanwhile cannot shift later pages.
    async fn timesheets(
        &self,
        tz: &TimeZone,
        from: Timestamp,
        to: Timestamp,
        extra: &[(&str, &str)],
    ) -> Result<Vec<Timesheet>> {
        let begin = to_kimai(from, tz);
        let size = PAGE.to_string();
        let mut cursor = to;
        let mut seen = HashSet::new();
        let mut items = Vec::new();
        loop {
            let end = to_kimai(cursor + MINUTE_REST, tz);
            let mut query = vec![
                ("begin", begin.as_str()),
                ("end", end.as_str()),
                ("orderBy", "begin"),
                ("order", "DESC"),
                ("size", size.as_str()),
            ];
            query.extend_from_slice(extra);
            let page: Vec<Timesheet> = self
                .client
                .get("listing timesheets", self.client.url("timesheets", &query)?)
                .await?;
            let full = page.len() >= PAGE;
            let before = items.len();
            let oldest = page.iter().filter_map(|t| from_kimai(&t.begin, tz)).min();
            items.extend(page.into_iter().filter(|t| seen.insert(t.id)));
            // Timesheets sharing the oldest minute come again; stop when nothing is new.
            match oldest {
                Some(oldest) if full && items.len() > before => cursor = oldest,
                _ => return Ok(items),
            }
        }
    }

    /// Running timesheets of the user.
    async fn active(&self) -> Result<Vec<Timesheet>> {
        self.client
            .get(
                "reading running timesheets",
                self.client.url("timesheets/active", &[])?,
            )
            .await
    }

    /// A timesheet already in Kimai for this entry, e.g. from an earlier
    /// attempt whose answer was lost (Kimai has no client-chosen ids).
    async fn existing(
        &self,
        tz: &TimeZone,
        entry: &TimeEntry,
        target: &SyncTarget,
        body: &Value,
    ) -> Result<Option<String>> {
        let start = floor_minute(entry.start);
        let (project, activity) = (body["project"].to_string(), body["activity"].to_string());
        let found = self
            .timesheets(
                tz,
                start,
                start,
                &[("project", &project), ("activity", &activity)],
            )
            .await?;
        Ok(found
            .into_iter()
            .filter_map(|t| to_remote(t, tz))
            .find(|r| matches_minute(entry, target, r))
            .map(|r| r.remote.key))
    }

    /// `GET /api/{path}` with `query`, as a full list.
    async fn catalog_items<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<Vec<T>> {
        self.client
            .get(&format!("listing {path}"), self.client.url(path, query)?)
            .await
    }
}

/// The timesheet as a remote entry; `None` (logged) when its times cannot be read.
fn to_remote(t: Timesheet, tz: &TimeZone) -> Option<RemoteEntry> {
    let start = from_kimai(&t.begin, tz);
    let end = t.end.as_deref().map(|e| from_kimai(e, tz));
    let (Some(start), None | Some(Some(_))) = (start, end) else {
        tracing::warn!(id = t.id, "Kimai timesheet with unreadable times skipped");
        return None;
    };
    Some(RemoteEntry {
        remote: RemoteRef::new(t.id.to_string()),
        sync_mode: SyncMode::Timer,
        kind: EntryKind::Work,
        start,
        end: end.flatten(),
        client_id: None,
        project_id: t.project.map(|p| p.id().to_string()),
        activity_id: t.activity.map(|a| a.id().to_string()),
        description: t.description.unwrap_or_default(),
        deleted: false,
        modified_by: None,
        locked: t.exported,
    })
}

/// Equal to the minute (what Kimai keeps).
fn matches_minute(local: &TimeEntry, target: &SyncTarget, remote: &RemoteEntry) -> bool {
    let minutes = TimeEntry {
        start: floor_minute(local.start),
        end: local.end.map(floor_minute),
        ..local.clone()
    };
    let remote = RemoteEntry {
        start: floor_minute(remote.start),
        end: remote.end.map(floor_minute),
        ..remote.clone()
    };
    same_entry(&minutes, target, &remote)
}

#[async_trait]
impl Provider for Kimai {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            sync_modes: vec![SyncMode::Timer],
            required_fields: vec![RequiredField::Project, RequiredField::Activity],
            // Not confirmed that Kimai clears an end through the API.
            reopen: false,
            breaks: false,
            ..Capabilities::default()
        }
    }

    fn setup_info(&self) -> SetupInfo {
        SetupInfo {
            display_name: DISPLAY_NAME.into(),
            steps: vec![
                "Enter your Kimai server's address, e.g. https://kimai.example.com (Kimai cloud: https://<your-name>.kimai.cloud).".into(),
                "In Kimai, open your user menu (top right) → My profile → API access and create an API token.".into(),
                "Copy the token right away: Kimai shows it only once.".into(),
            ],
            credentials_url: None,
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
        let version = async {
            self.client
                .get::<Value>(
                    "reading the Kimai version",
                    self.client.url("version", &[])?,
                )
                .await
        };
        let (me, version) = tokio::join!(self.me(), version);
        let (me, _) = me?;
        // For the log only: endpoint paths may differ between Kimai versions.
        if let Ok(v) = version {
            let version = v.get("version").and_then(|v| v.as_str()).unwrap_or("?");
            tracing::info!(version, "Kimai server");
        }
        let base = self.client.base()?;
        Ok(Identity {
            person: me.name().to_owned(),
            organization: server_label(base),
            warnings: connection_warnings(base),
            ..Identity::default()
        })
    }

    async fn ping(&self) -> Result<()> {
        self.client
            .get::<serde::de::IgnoredAny>("checking the connection", self.client.url("ping", &[])?)
            .await
            .map(drop)
    }

    async fn catalog(&self) -> Result<Catalog> {
        // The time zone is refreshed with the catalog.
        let (
            _,
            customers,
            active_customers,
            projects,
            active_projects,
            activities,
            active_activities,
        ) = tokio::try_join!(
            self.me(),
            self.catalog_items::<Customer>("customers", &[("visible", ALL)]),
            self.catalog_items::<Customer>("customers", &[("visible", VISIBLE)]),
            // Projects outside their start/end dates too, for old entries' names.
            self.catalog_items::<WireProject>(
                "projects",
                &[("visible", ALL), ("ignoreDates", "1")]
            ),
            // Visible and within their dates.
            self.catalog_items::<WireProject>("projects", &[("visible", VISIBLE)]),
            self.catalog_items::<WireActivity>("activities", &[("visible", ALL)]),
            self.catalog_items::<WireActivity>("activities", &[("visible", VISIBLE)]),
        )?;
        // Hidden (or, for projects, outside their dates) items are archived:
        // not offered for new entries, but old entries keep their names.
        let active_customers: HashSet<u64> = active_customers.iter().map(|c| c.id).collect();
        let active_projects: HashSet<u64> = active_projects.iter().map(|p| p.id).collect();
        let active_activities: HashSet<u64> = active_activities.iter().map(|a| a.id).collect();
        Ok(Catalog {
            clients: customers
                .into_iter()
                .map(|c| CatalogClient {
                    archived: !active_customers.contains(&c.id),
                    id: c.id.to_string(),
                    name: c.name,
                    color: crate::wire::color(c.color.as_deref(), c.color_safe.as_deref()),
                })
                .collect(),
            projects: projects
                .into_iter()
                .map(|p| Project {
                    archived: !active_projects.contains(&p.id)
                        || p.customer
                            .is_some_and(|c| !active_customers.contains(&c.id())),
                    id: p.id.to_string(),
                    name: p.name,
                    client_id: p.customer.map(|c| c.id().to_string()),
                    color: crate::wire::color(p.color.as_deref(), p.color_safe.as_deref()),
                })
                .collect(),
            activities: activities
                .into_iter()
                .map(|a| Activity {
                    archived: !active_activities.contains(&a.id)
                        || a.project
                            .is_some_and(|p| !active_projects.contains(&p.id())),
                    id: a.id.to_string(),
                    name: a.name,
                    project_id: a.project.map(|p| p.id().to_string()),
                })
                .collect(),
            break_types: Vec::new(),
        })
    }

    async fn start(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        self.create(
            &TimeEntry {
                end: None,
                ..entry.clone()
            },
            target,
        )
        .await
    }

    /// Sets `end` (Kimai's stop endpoint always ends at the server's "now",
    /// which is wrong for a stop sent later, e.g. after being offline).
    async fn stop(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        let remote = target
            .remote
            .clone()
            .ok_or(ProviderError::Unsupported("stop before start"))?;
        let end = entry
            .end
            .ok_or(ProviderError::Unsupported("stop without an end"))?;
        let body = json!({"end": to_kimai(end, &self.tz().await?)});
        self.patch("stopping a timesheet", &body, entry, target, remote)
            .await
    }

    async fn create(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        let tz = self.tz().await?;
        let body = fields(entry, target, &tz)?;
        if let Some(id) = self.existing(&tz, entry, target, &body).await? {
            return Ok(RemoteRef::new(id));
        }
        let op = if entry.end.is_some() {
            "creating a timesheet"
        } else {
            "starting a timesheet"
        };
        let url = self.client.url("timesheets", &[])?;
        let id = self.write(op, Method::POST, url, &body).await?;
        Ok(RemoteRef::new(id.to_string()))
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
        let mut body = fields(after, target, &self.tz().await?)?;
        if after.end.is_none() {
            // Running locally but ended in Kimai (e.g. stopped in the web UI):
            // local data wins, so the timesheet runs again.
            body["end"] = Value::Null;
        }
        self.patch("changing a timesheet", &body, after, target, remote)
            .await
    }

    async fn delete(&self, _entry: &TimeEntry, target: &SyncTarget) -> Result<()> {
        let Some(remote) = &target.remote else {
            return Ok(());
        };
        match self
            .client
            .send(
                "deleting a timesheet",
                Method::DELETE,
                self.timesheet_url(remote)?,
                None,
            )
            .await
        {
            Ok(_) => Ok(()),
            Err(e) if is_gone(&e) => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// Running entries come first, newest first: core's merge imports the
    /// first unknown running entry and skips the rest while one runs, so only
    /// the newest is imported when several run in Kimai.
    async fn list(&self, range: DateRange) -> Result<Vec<RemoteEntry>> {
        let tz = self.tz().await?;
        let (mut sheets, active) = tokio::try_join!(
            self.timesheets(&tz, range.start - LOOKBACK, range.end, &[]),
            // Timers that began before the lookback still overlap the range.
            self.active(),
        )?;
        for a in active {
            if !sheets.iter().any(|s| s.id == a.id) {
                sheets.push(a);
            }
        }
        let mut entries: Vec<RemoteEntry> = sheets
            .into_iter()
            .filter_map(|t| to_remote(t, &tz))
            .filter(|e| range.overlaps(e.start, e.end))
            .collect();
        entries.sort_by_key(|e| (e.end.is_some(), std::cmp::Reverse(e.start)));
        let running = entries.iter().filter(|e| e.end.is_none()).count();
        if self.running_warned.swap(running, Ordering::Relaxed) != running && running > 1 {
            tracing::warn!(
                running,
                "several timesheets run in Kimai; Stint imports only the newest and leaves the others"
            );
        }
        Ok(entries)
    }

    /// Kimai keeps whole minutes.
    fn matches_local(&self, local: &TimeEntry, target: &SyncTarget, remote: &RemoteEntry) -> bool {
        matches_minute(local, target, remote)
    }

    /// Exported timesheets are locked in Kimai: their version wins.
    fn is_foreign_change(&self, remote: &RemoteEntry) -> bool {
        remote.locked
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tt_core::model::AccountId;

    fn ts(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    fn target() -> SyncTarget {
        SyncTarget {
            project_id: Some("3".into()),
            activity_id: Some("5".into()),
            ..SyncTarget::new(AccountId::new(), SyncMode::Timer)
        }
    }

    #[test]
    fn sub_minute_differences_are_equal() {
        let mut local = TimeEntry::started(ts("2026-11-02T09:00:42Z"));
        local.end = Some(ts("2026-11-02T10:30:15Z"));
        let target = target();
        let remote = RemoteEntry {
            start: ts("2026-11-02T09:00:00Z"),
            end: Some(ts("2026-11-02T10:30:00Z")),
            ..RemoteEntry::from_local(&local, &target, RemoteRef::new("7"))
        };
        assert!(matches_minute(&local, &target, &remote));
        let later = RemoteEntry {
            end: Some(ts("2026-11-02T10:31:00Z")),
            ..remote
        };
        assert!(!matches_minute(&local, &target, &later));
    }

    #[test]
    fn plain_http_warns_while_typing() {
        let typed = |server: &str| credential_warnings(&credentials(server, ""));
        assert_eq!(
            typed("http://kimai.example.com"),
            [http::UNENCRYPTED_WARNING]
        );
        assert_eq!(
            typed("http://192.168.1.5:8001/kimai"),
            [http::UNENCRYPTED_WARNING]
        );
        for quiet in [
            "",
            "kimai.example.com",
            "https://kimai.example.com",
            "http://localhost:8001",
            "http://",
        ] {
            assert_eq!(typed(quiet), Vec::<String>::new(), "{quiet}");
        }
    }

    #[test]
    fn project_and_activity_are_required_ids() {
        let entry = TimeEntry::started(ts("2026-11-02T09:00:00Z"));
        assert_eq!(
            fields(&entry, &target(), &TimeZone::UTC).unwrap(),
            json!({"project": 3, "activity": 5, "description": "", "begin": "2026-11-02T09:00:00"})
        );
        let no_activity = SyncTarget {
            activity_id: None,
            ..target()
        };
        let e = fields(&entry, &no_activity, &TimeZone::UTC).unwrap_err();
        assert_eq!(
            e.message(),
            "Kimai needs a project and an activity for every entry"
        );
    }

    #[test]
    fn exported_timesheets_are_locked() {
        let sheet = |exported| Timesheet {
            id: 5,
            begin: "2026-11-02T10:00:00+0100".into(),
            end: Some("2026-11-02T11:00:00+0100".into()),
            project: None,
            activity: None,
            description: None,
            exported,
        };
        let kimai = Kimai::new(&credentials("", ""));
        let locked = to_remote(sheet(true), &TimeZone::UTC).unwrap();
        assert!(locked.locked);
        assert!(kimai.is_foreign_change(&locked));
        assert!(!to_remote(sheet(false), &TimeZone::UTC).unwrap().locked);
    }
}
