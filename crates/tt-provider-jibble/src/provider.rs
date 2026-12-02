//! The Jibble [`Provider`]: clock in/out punches or hour entries.
//!
//! Clock in/out: an entry is an `In` punch (remote key) ended by an `Out`
//! (`extra["out"]`) or by the next `In` (a switch, `extra["next_in"]`); an
//! entry started by a switch records the previous `In` (`extra["prev_in"]`).
//! Hour entry: one `HourEntries` record (remote key), created when the entry
//! stops; while it runs it exists only locally ([`Provider::runs_locally`]).

use std::sync::Mutex;
use std::time::Instant;

use async_trait::async_trait;
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde_json::{Value, json};
use tt_core::history::{local_date, start_of_day};
use tt_core::model::{
    Activity, BreakType, Catalog, Client as CatalogClient, Identity, Project, RemoteRef, SyncMode,
    SyncTarget, TimeEntry,
};
use tt_core::provider::{
    Capabilities, CredentialField, Credentials, DateRange, EntryChange, Provider, ProviderError,
    RemoteEntry, RequiredField, Result, SetupInfo,
};
use uuid::Uuid;

use crate::breaks;
use crate::client::Client;
use crate::duration;
use crate::hosts::Hosts;
use crate::odata::Query;
use crate::timeline::{self, NEXT_IN, OUT, PREV_IN};
use crate::wire::{HourEntry, Named, Page, PayPeriod, Policy, Punch, WireProject, is_archived};

pub const KIND: &str = "jibble";
pub const DISPLAY_NAME: &str = "Jibble";
/// Credential field keys.
pub const CLIENT_ID: &str = "client_id";
pub const CLIENT_SECRET: &str = "client_secret";

/// How a switch (start while running) is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    /// One `In` at the new start (Jibble's own Switch Activity).
    SingleIn,
    /// `Out` then `In` at the same time, when an `In` while clocked in is refused.
    OutThenIn,
}

/// An `In` while clocked in is accepted (checked live, `API_NOTES.md`).
pub const SWITCH: Switch = Switch::SingleIn;

/// Records breaks as `Out` punches with the schedule's `breakId` and loads
/// break types from the person's schedule. The shape is not confirmed live
/// (`API_NOTES.md` B1–B4); until it is, breaks are off (breaks made in
/// Jibble's apps are still read).
pub const BREAK_PUNCHES: bool = false;

/// How long pay periods are reused (they change about weekly).
const PAY_PERIODS_TTL: std::time::Duration = std::time::Duration::from_hours(1);

const NAMESPACE: Uuid = Uuid::from_u128(0x5f1e_2c4a_7b3d_4e8f_9a10_b2c3_d4e5_f607);

/// Punch and hour-entry times: whole seconds, UTC.
fn wire_time(t: Timestamp) -> String {
    t.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// A new punch or hour entry: its id, the person, and the device info Jibble
/// requires (`platform`). Punches add `clientType`, which hour entries need not
/// carry (so device rules stay a clock in/out matter).
fn new_record(id: &str, person: &str) -> Value {
    json!({
        "id": id,
        "personId": person,
        "platform": {
            "clientVersion": concat!("stint ", env!("CARGO_PKG_VERSION")),
            "os": std::env::consts::OS,
            "deviceModel": "desktop",
            "deviceName": "Stint",
        },
    })
}

/// Adds `extra`'s fields to the object `body`.
fn merge(body: &mut Value, extra: Value) {
    if let (Value::Object(b), Value::Object(e)) = (body, extra) {
        b.extend(e);
    }
}

/// The fields Stint sets on punches and hour entries.
fn fields(entry: &TimeEntry, target: &SyncTarget) -> Value {
    json!({"projectId": target.project_id, "activityId": target.activity_id, "note": entry.description})
}

/// Credentials from the setup fields.
pub fn credentials(client_id: &str, client_secret: &str) -> Credentials {
    Credentials::from([
        (CLIENT_ID.to_owned(), client_id.to_owned()),
        (CLIENT_SECRET.to_owned(), client_secret.to_owned()),
    ])
}

#[derive(Default)]
struct PayPeriodCache {
    fetched: Option<(Instant, Date, Date)>,
    periods: Vec<PayPeriod>,
    warned: bool,
}

pub struct Jibble {
    client: Client,
    switch: Switch,
    breaks: bool,
    /// Break types of the person's schedule, from the last catalog.
    break_types: Mutex<Vec<BreakType>>,
    policy: Mutex<Option<Policy>>,
    pay_periods: tokio::sync::Mutex<PayPeriodCache>,
}

impl Jibble {
    pub fn new(hosts: Hosts, credentials: &Credentials) -> Self {
        let get = |k: &str| {
            credentials
                .get(k)
                .map_or_else(String::new, |v| v.trim().to_owned())
        };
        Self {
            client: Client::new(hosts, get(CLIENT_ID), get(CLIENT_SECRET)),
            switch: SWITCH,
            breaks: BREAK_PUNCHES,
            break_types: Mutex::default(),
            policy: Mutex::default(),
            pay_periods: tokio::sync::Mutex::default(),
        }
    }

    #[must_use]
    pub fn with_switch(mut self, switch: Switch) -> Self {
        self.switch = switch;
        self
    }

    /// Records breaks (once the break punch shape is confirmed).
    #[must_use]
    pub fn with_breaks(mut self, enabled: bool) -> Self {
        self.breaks = enabled;
        self
    }

    /// Break types of the person's schedule (B2). Best effort: without them
    /// Jibble offers no breaks (an `Out` without `breakId` is a clock-out).
    async fn fetch_break_types(&self) -> Vec<BreakType> {
        let load = async {
            let id = self.client.person().await?;
            let ws = &self.client.hosts.workspace;
            let person: breaks::PersonSchedule = self
                .client
                .get(
                    Query::new(ws, &format!("People({id})"))
                        .select(&["id", "scheduleId"])
                        .url(),
                )
                .await?;
            let Some(schedule) = person.schedule_id else {
                return Ok(Vec::new());
            };
            let schedules = self
                .client
                .get_all::<breaks::Schedule>(Query::new(ws, "Schedules"))
                .await?;
            Ok::<_, ProviderError>(breaks::types(&schedules, &schedule))
        };
        load.await.unwrap_or_else(|e| {
            tracing::warn!(error = %e, "Jibble break types unavailable; no breaks offered");
            Vec::new()
        })
    }

    async fn fetch_policy(&self) -> Result<Policy> {
        let page: Page<Value> = self
            .client
            .get(Query::new(&self.client.hosts.workspace, "Organizations").url())
            .await?;
        let policy = page.value.first().map_or_default(Policy::from_organization);
        *self.policy.lock().unwrap() = Some(policy.clone());
        Ok(policy)
    }

    /// The organization's policy, read once and refreshed with the catalog.
    async fn policy(&self) -> Result<Policy> {
        let cached = self.policy.lock().unwrap().clone();
        match cached {
            Some(p) => Ok(p),
            None => self.fetch_policy().await,
        }
    }

    /// Idempotent id for one record of one queued operation.
    fn record_id(target: &SyncTarget, role: &str) -> String {
        if target.request_key.is_empty() {
            // Not sent by the sync engine (no queued operation): nothing to retry.
            Uuid::new_v4().to_string()
        } else {
            Uuid::new_v5(
                &NAMESPACE,
                format!("{}:{role}", target.request_key).as_bytes(),
            )
            .to_string()
        }
    }

    fn tracking(&self, path: &str) -> Query {
        Query::new(&self.client.hosts.tracking, path)
    }

    async fn punch(
        &self,
        kind: &str,
        id: &str,
        at: Timestamp,
        entry: Option<&TimeEntry>,
        target: &SyncTarget,
    ) -> Result<()> {
        let mut body = new_record(id, &self.client.person().await?);
        body["type"] = json!(kind);
        body["clientType"] = json!("Web");
        body["time"] = json!(wire_time(at));
        if let Some(e) = entry {
            merge(&mut body, self.fields(e, target));
        }
        self.client
            .create(self.tracking("TimeEntries").url(), body)
            .await
            .map(drop)
    }

    /// A punch's entry fields: project, activity and note, or a break's `breakId`.
    fn fields(&self, entry: &TimeEntry, target: &SyncTarget) -> Value {
        if entry.is_break() {
            breaks::punch_fields(self.break_id(entry).as_deref())
        } else {
            fields(entry, target)
        }
    }

    /// The `breakId` of a break entry's type, from the loaded break types.
    fn break_id(&self, entry: &TimeEntry) -> Option<String> {
        let types = self.break_types.lock().unwrap();
        breaks::id_of(&types, tt_core::breaks::name(entry)).map(str::to_owned)
    }

    async fn patch(&self, set: &str, id: &str, body: Value) -> Result<()> {
        self.client
            .patch(self.tracking(&format!("{set}({id})")).url(), body)
            .await
    }

    async fn move_punch(&self, id: &str, at: Timestamp) -> Result<()> {
        self.patch("TimeEntries", id, json!({"time": wire_time(at)}))
            .await
    }

    /// Archives a punch or hour entry; one already gone or archived counts as archived.
    async fn archive(&self, set: &str, id: &str) -> Result<()> {
        match self.patch(set, id, json!({"status": "Archived"})).await {
            Err(ProviderError::Rejected { status: 404, .. }) => Ok(()),
            r => r,
        }
    }

    async fn hour_body(
        &self,
        entry: &TimeEntry,
        target: &SyncTarget,
        end: Timestamp,
    ) -> Result<Value> {
        let tz = self.policy().await?.tz;
        let mut body = fields(entry, target);
        body["date"] = json!(local_date(entry.start, &tz).to_string());
        body["duration"] = json!(duration::format(end - entry.start));
        Ok(body)
    }

    async fn create_hour_entry(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        let end = entry.end.ok_or(ProviderError::Unsupported(
            "hour entries are created when they stop",
        ))?;
        let id = Self::record_id(target, "hour");
        let mut body = new_record(&id, &self.client.person().await?);
        merge(&mut body, self.hour_body(entry, target, end).await?);
        let created = self
            .client
            .create(self.tracking("HourEntries").url(), body)
            .await?;
        Ok(RemoteRef::new(
            created.get("id").and_then(Value::as_str).unwrap_or(&id),
        ))
    }

    /// Frozen (approved or locked) pay periods covering `from..=to`, reused
    /// for an hour. Unavailable periods (e.g. no permission) are logged once.
    async fn frozen_periods(&self, person: &str, from: Date, to: Date) -> Vec<PayPeriod> {
        let mut cache = self.pay_periods.lock().await;
        let fresh = cache
            .fetched
            .is_some_and(|(at, f, t)| at.elapsed() < PAY_PERIODS_TTL && f <= from && to <= t);
        if !fresh {
            let q = Query::new(&self.client.hosts.attendance, "PayPeriodSummary").filter(format!(
                "personId eq {person} and endDate ge {from} and startDate le {to}"
            ));
            match self.client.get_all::<PayPeriod>(q).await {
                Ok(p) => {
                    cache.periods = p.into_iter().filter(PayPeriod::frozen).collect();
                    cache.fetched = Some((Instant::now(), from, to));
                }
                Err(e) if !cache.warned => {
                    cache.warned = true;
                    tracing::warn!(error = %e, "Jibble pay periods unavailable; locked periods not detected");
                }
                Err(_) => {}
            }
        }
        cache.periods.clone()
    }
}

#[async_trait]
impl Provider for Jibble {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            // A break needs a schedule break: Jibble has no untyped break.
            // (Types are only loaded while breaks are on.)
            breaks: !self.break_types.lock().unwrap().is_empty(),
            ..capabilities(&self.policy.lock().unwrap().clone().unwrap_or_default())
        }
    }

    fn setup_info(&self) -> SetupInfo {
        SetupInfo {
            display_name: DISPLAY_NAME.into(),
            steps: vec![
                "Sign in to the Jibble web app.".into(),
                "Open Organization settings → API credentials and create new credentials.".into(),
                "Copy the client ID and the client secret into the fields below.".into(),
            ],
            credentials_url: Some("https://web.jibble.io".into()),
            fields: vec![
                CredentialField {
                    key: CLIENT_ID.into(),
                    label: "Client ID".into(),
                    secret: false,
                },
                CredentialField {
                    key: CLIENT_SECRET.into(),
                    label: "Client secret".into(),
                    secret: true,
                },
            ],
        }
    }

    async fn verify(&self) -> Result<Identity> {
        let id = self.client.person().await?;
        let person: Value = self
            .client
            .get(
                Query::new(&self.client.hosts.workspace, &format!("People({id})"))
                    .select(&["id", "fullName"])
                    .url(),
            )
            .await?;
        let policy = self.fetch_policy().await?;
        Ok(Identity {
            person: person
                .get("fullName")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            organization: policy.name.clone(),
            warnings: policy.warnings(),
            ..Identity::default()
        })
    }

    async fn ping(&self) -> Result<()> {
        let id = self.client.person().await?;
        match self
            .client
            .get::<Value>(
                self.tracking(&format!("People({id})/LatestTimeEntry"))
                    .url(),
            )
            .await
        {
            // No punch yet (204, or 404): still a successful round trip.
            Ok(_) | Err(ProviderError::Rejected { status: 404, .. }) => Ok(()),
            Err(e) => Err(e),
        }
    }

    async fn catalog(&self) -> Result<Catalog> {
        let ws = &self.client.hosts.workspace;
        let named = ["id", "name", "status"];
        // The policy (warnings, time zone) is refreshed with the catalog.
        let (_, clients, projects, activities, break_types) = tokio::try_join!(
            self.fetch_policy(),
            self.client
                .get_all::<Named>(Query::new(ws, "Clients").select(&named)),
            self.client.get_all::<WireProject>(
                Query::new(ws, "Projects").expand("client($select=id,name)")
            ),
            self.client
                .get_all::<Named>(Query::new(ws, "Activities").select(&named)),
            async {
                Ok(if self.breaks {
                    self.fetch_break_types().await
                } else {
                    Vec::new()
                })
            },
        )?;
        self.break_types.lock().unwrap().clone_from(&break_types);
        Ok(Catalog {
            clients: clients
                .into_iter()
                .map(|c| CatalogClient {
                    archived: is_archived(c.status.as_deref()),
                    id: c.id,
                    name: c.name,
                })
                .collect(),
            projects: projects
                .into_iter()
                .map(|p| Project {
                    archived: is_archived(p.status.as_deref()),
                    client_id: p.client.map(|c| c.id).or(p.client_id),
                    id: p.id,
                    name: p.name,
                })
                .collect(),
            activities: activities
                .into_iter()
                .map(|a| Activity {
                    archived: is_archived(a.status.as_deref()),
                    id: a.id,
                    name: a.name,
                    project_id: None,
                })
                .collect(),
            break_types,
        })
    }

    async fn start(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        let id = Self::record_id(target, "in");
        let kind = if entry.is_break() {
            if self.break_id(entry).is_none() {
                return Err(ProviderError::Unsupported(
                    "breaks without a schedule break",
                ));
            }
            "Out"
        } else {
            "In"
        };
        self.punch(kind, &id, entry.start, Some(entry), target)
            .await?;
        Ok(RemoteRef::new(id))
    }

    /// `SingleIn` sends a switch as one `In`; with `OutThenIn` core sends the
    /// stop and the start separately (`Out` + `In`).
    fn has_switch(&self) -> bool {
        self.switch == Switch::SingleIn
    }

    /// One `In` for the new entry ends the running one (Jibble's Switch
    /// Activity).
    async fn switch(
        &self,
        _stopped: &TimeEntry,
        stopped_target: &SyncTarget,
        started: &TimeEntry,
        started_target: &SyncTarget,
    ) -> Result<(RemoteRef, RemoteRef)> {
        let stopped_remote = stopped_target
            .remote
            .clone()
            .ok_or(ProviderError::Unsupported("switch before start"))?;
        // The new In ends the stopped entry, so deleting the new entry keeps it.
        let started_remote = self
            .start(started, started_target)
            .await?
            .with(PREV_IN, &stopped_remote.key);
        Ok((
            stopped_remote.with(NEXT_IN, &started_remote.key),
            started_remote,
        ))
    }

    async fn stop(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        if target.sync_mode == SyncMode::HourEntry {
            return self.create_hour_entry(entry, target).await;
        }
        let remote = target
            .remote
            .clone()
            .ok_or(ProviderError::Unsupported("stop before start"))?;
        let end = entry
            .end
            .ok_or(ProviderError::Unsupported("stop without an end"))?;
        let id = Self::record_id(target, "out");
        self.punch("Out", &id, end, None, target).await?;
        Ok(remote.with(OUT, id))
    }

    async fn create(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        if target.sync_mode == SyncMode::HourEntry {
            return self.create_hour_entry(entry, target).await;
        }
        let remote = self.start(entry, target).await?;
        if entry.end.is_none() {
            return Ok(remote);
        }
        self.stop(
            entry,
            &SyncTarget {
                remote: Some(remote),
                ..target.clone()
            },
        )
        .await
    }

    async fn update(
        &self,
        before: &TimeEntry,
        after: &TimeEntry,
        target: &SyncTarget,
    ) -> Result<RemoteRef> {
        let Some(mut remote) = target.remote.clone() else {
            return self.create(after, target).await;
        };
        if target.sync_mode == SyncMode::HourEntry {
            let end = after
                .end
                .ok_or(ProviderError::Unsupported("hour entries cannot run"))?;
            self.patch(
                "HourEntries",
                &remote.key,
                self.hour_body(after, target, end).await?,
            )
            .await?;
            return Ok(remote);
        }
        // Jibble checks the punch sequence on every change: removals first,
        // then moves that never cross (an entry moving later moves its end
        // first), then new punches.
        // Restoring after a pull: punches the provider has but we did not
        // send were made elsewhere (e.g. a clock-out on the phone) and go.
        if let Some(seen) = before
            .target(target.account_id)
            .and_then(|t| t.remote.as_ref())
            .filter(|r| r.key == remote.key)
        {
            for key in [OUT, NEXT_IN] {
                if let Some(foreign) = seen.get(key).filter(|p| remote.get(key) != Some(*p)) {
                    self.archive("TimeEntries", foreign).await?;
                }
            }
        }
        // Reopened: its Out goes, the entry runs again.
        if after.end.is_none()
            && let Some(out) = remote.extra.remove(OUT)
        {
            self.archive("TimeEntries", &out).await?;
        }
        // The punch that ends the entry: its own Out, or the next entry's In
        // (a shared boundary: moving it moves the neighbour's start too).
        let boundary = remote
            .get(OUT)
            .or_else(|| remote.get(NEXT_IN))
            .map(str::to_owned);
        let moved_end = boundary
            .clone()
            .zip(after.end.filter(|end| before.end != Some(*end)));
        let end_first = after.start > before.start;
        if end_first && let Some((punch, end)) = &moved_end {
            self.move_punch(punch, *end).await?;
        }
        let mut body = self.fields(after, target);
        body["time"] = json!(wire_time(after.start));
        self.patch("TimeEntries", &remote.key, body).await?;
        if !end_first && let Some((punch, end)) = &moved_end {
            self.move_punch(punch, *end).await?;
        }
        if let (Some(end), None) = (after.end, &boundary) {
            let id = Self::record_id(target, "out");
            self.punch("Out", &id, end, None, target).await?;
            remote = remote.with(OUT, id);
        }
        Ok(remote)
    }

    async fn delete(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<()> {
        let Some(remote) = &target.remote else {
            return Ok(());
        };
        if target.sync_mode == SyncMode::HourEntry {
            return self.archive("HourEntries", &remote.key).await;
        }
        // The entry's own In goes; a following entry's In stays.
        if remote.get(PREV_IN).is_none() {
            // Jibble refuses an Out without an In: the own Out goes first.
            if let Some(out) = remote.get(OUT) {
                self.archive("TimeEntries", out).await?;
            }
            return self.archive("TimeEntries", &remote.key).await;
        }
        // Started by a switch: the previous entry must still end here.
        self.archive("TimeEntries", &remote.key).await?;
        match remote.get(OUT) {
            Some(out) => self.move_punch(out, entry.start).await,
            None => {
                self.punch(
                    "Out",
                    &Self::record_id(target, "delete-out"),
                    entry.start,
                    None,
                    target,
                )
                .await
            }
        }
    }

    async fn list(&self, range: DateRange) -> Result<Vec<RemoteEntry>> {
        let person = self.client.person().await?;
        let tz = self.policy().await?.tz;
        // belongsToDate and hour-entry dates are local dates in the org's zone:
        // widen by a day each side to cover the whole UTC range.
        let from = local_date(range.start, &tz)
            .yesterday()
            .unwrap_or(Date::MIN);
        let to = local_date(range.end, &tz).tomorrow().unwrap_or(Date::MAX);
        let (punches, hours, frozen) = tokio::join!(
            self.client.get_all::<Punch>(
                self.tracking("TimeEntries")
                    .filter(format!(
                        "belongsToDate ge {from} and belongsToDate le {to} and personId eq {person}"
                    ))
                    .orderby("time asc"),
            ),
            self.client.get_all::<HourEntry>(
                self.tracking("HourEntries")
                    .filter(format!(
                        "date ge {from} and date le {to} and personId eq {person}"
                    ))
                    .orderby("createdAt asc"),
            ),
            self.frozen_periods(&person, from, to),
        );
        let punches = punches?;
        let mut entries = {
            let types = self.break_types.lock().unwrap();
            timeline::entries_with_breaks(&punches, &|id| breaks::name_of(&types, id))
        };
        for h in hours? {
            match duration::parse(&h.duration) {
                Some(d) => entries.push(timeline::hour_entry(&h, start_of_day(h.date, &tz), d)),
                None => {
                    tracing::warn!(entry = %h.id, duration = %h.duration, "Jibble hour entry with an unreadable duration skipped");
                }
            }
        }
        for e in &mut entries {
            let date = local_date(e.start, &tz);
            e.locked |= frozen.iter().any(|p| p.contains(date));
        }
        Ok(entries)
    }

    fn matches_local(&self, local: &TimeEntry, target: &SyncTarget, remote: &RemoteEntry) -> bool {
        let same_fields = local.description == remote.description
            && target.project_id == remote.project_id
            && target.activity_id == remote.activity_id;
        if remote.sync_mode == SyncMode::HourEntry {
            // Jibble keeps the date and the duration only.
            let tz = self
                .policy
                .lock()
                .unwrap()
                .as_ref()
                .map_or(TimeZone::UTC, |p| p.tz.clone());
            let len = |s: Timestamp, e: Option<Timestamp>| e.map(|e| (e - s).as_secs());
            return same_fields
                && local_date(local.start, &tz) == local_date(remote.start, &tz)
                && len(local.start, local.end) == len(remote.start, remote.end);
        }
        // Punch times have whole seconds.
        let sec = |t: Timestamp| t.as_second();
        same_fields
            && sec(local.start) == sec(remote.start)
            && local.end.map(sec) == remote.end.map(sec)
    }

    fn runs_locally(&self, mode: SyncMode) -> bool {
        mode == SyncMode::HourEntry
    }

    /// Punches form one timeline; hour entries may overlap.
    fn allows_overlap(&self, mode: SyncMode) -> bool {
        mode != SyncMode::ClockInOut
    }

    /// Jibble names no editor on punches or hour entries (checked live), so
    /// only locked records and approved/locked pay periods count as foreign.
    fn is_foreign_change(&self, remote: &RemoteEntry) -> bool {
        remote.locked
    }

    fn edit_impact(
        &self,
        before: &TimeEntry,
        after: &TimeEntry,
        neighbours: &[TimeEntry],
    ) -> Vec<EntryChange> {
        edit_impact(before, after, neighbours)
    }

    /// Past entries fit hour entries best.
    fn backfill_sync_mode(&self, _account_default: SyncMode) -> SyncMode {
        SyncMode::HourEntry
    }
}

/// What Jibble supports for an organization.
pub fn capabilities(policy: &Policy) -> Capabilities {
    Capabilities {
        backdated_start: policy.offline_allowed,
        running_timer: true,
        edit: policy.edit_allowed,
        delete: true,
        // Jibble punches have no client; the client is the project's.
        clients: true,
        activities: true,
        sync_modes: vec![SyncMode::ClockInOut, SyncMode::HourEntry],
        required_fields: if policy.activity_required {
            vec![RequiredField::Activity]
        } else {
            Vec::new()
        },
        reopen: true,
        breaks: false,
        max_description_len: None,
    }
}

/// The clock-in/out remote ids of an entry, if it has them.
fn punches(e: &TimeEntry) -> Option<&RemoteRef> {
    e.targets
        .iter()
        .filter(|t| t.sync_mode == SyncMode::ClockInOut)
        .find_map(|t| t.remote.as_ref())
}

/// Other entries an edit of a clock in/out entry also changes: a moved
/// boundary shared with a neighbour (switch punch) moves the neighbour too,
/// and a start inside another entry splits it (its end moves to that start).
/// Hour entries may overlap: no impact.
pub fn edit_impact(
    before: &TimeEntry,
    after: &TimeEntry,
    neighbours: &[TimeEntry],
) -> Vec<EntryChange> {
    if !after
        .targets
        .iter()
        .any(|t| t.sync_mode == SyncMode::ClockInOut)
    {
        return Vec::new();
    }
    let others = || neighbours.iter().filter(|n| n.id != after.id && !n.deleted);
    let mut changes: Vec<EntryChange> = Vec::new();
    if let Some(me) = punches(after).or_else(|| punches(before)) {
        if after.end != before.end
            && let (Some(end), Some(next)) = (after.end, me.get(NEXT_IN))
            && let Some(n) = others().find(|n| punches(n).is_some_and(|r| r.key == next))
        {
            changes.push(EntryChange {
                id: n.id,
                start: end,
                end: n.end,
            });
        }
        if after.start != before.start
            && let Some(n) = others()
                .find(|n| punches(n).is_some_and(|r| r.get(NEXT_IN) == Some(me.key.as_str())))
        {
            changes.push(EntryChange {
                id: n.id,
                start: n.start,
                end: Some(after.start),
            });
        }
    }
    // Hour entries may overlap: only clock in/out neighbours split.
    let clocked = |n: &TimeEntry| {
        n.targets
            .iter()
            .any(|t| t.sync_mode == SyncMode::ClockInOut)
    };
    for n in others().filter(|n| clocked(n)) {
        let inside = n.start < after.start && n.end.is_none_or(|e| e > after.start);
        if inside && !changes.iter().any(|c| c.id == n.id) {
            changes.push(EntryChange {
                id: n.id,
                start: n.start,
                end: Some(after.start),
            });
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use tt_core::model::AccountId;

    use super::*;

    fn at(h: u32, m: u32) -> Timestamp {
        format!("2026-11-02T{h:02}:{m:02}:00Z").parse().unwrap()
    }

    fn clock(start: (u32, u32), end: Option<(u32, u32)>, remote: RemoteRef) -> TimeEntry {
        let mut e = TimeEntry::started(at(start.0, start.1));
        e.end = end.map(|(h, m)| at(h, m));
        let mut t = SyncTarget::new(AccountId::LOCAL, SyncMode::ClockInOut);
        t.remote = Some(remote);
        e.targets.push(t);
        e
    }

    #[test]
    fn moving_a_shared_boundary_moves_the_neighbour() {
        // A 09:00–10:30, B 10:30–12:00 sharing B's In.
        let a = clock(
            (9, 0),
            Some((10, 30)),
            RemoteRef::new("in-a").with(NEXT_IN, "in-b"),
        );
        let b = clock(
            (10, 30),
            Some((12, 0)),
            RemoteRef::new("in-b")
                .with(PREV_IN, "in-a")
                .with(OUT, "out-b"),
        );
        // B's start to 10:15: A ends at 10:15.
        let mut b2 = b.clone();
        b2.start = at(10, 15);
        assert_eq!(
            edit_impact(&b, &b2, &[a.clone(), b.clone()]),
            [EntryChange {
                id: a.id,
                start: at(9, 0),
                end: Some(at(10, 15))
            }]
        );
        // A's end to 10:45: B starts at 10:45.
        let mut a2 = a.clone();
        a2.end = Some(at(10, 45));
        assert_eq!(
            edit_impact(&a, &a2, &[a.clone(), b.clone()]),
            [EntryChange {
                id: b.id,
                start: at(10, 45),
                end: Some(at(12, 0))
            }]
        );
        // Description only: nothing else changes.
        let mut a3 = a.clone();
        a3.description = "x".into();
        assert_eq!(edit_impact(&a, &a3, &[a.clone(), b]), Vec::new());
    }

    #[test]
    fn capabilities_follow_the_policy() {
        assert_eq!(
            capabilities(&Policy::default()).sync_modes,
            [SyncMode::ClockInOut, SyncMode::HourEntry]
        );
        let strict = Policy {
            offline_allowed: false,
            edit_allowed: false,
            activity_required: true,
            ..Policy::default()
        };
        let c = capabilities(&strict);
        assert!(!c.backdated_start && !c.edit);
        assert_eq!(c.required_fields, [RequiredField::Activity]);
    }

    #[test]
    fn backdated_start_splits_the_running_entry() {
        let a = clock((9, 0), None, RemoteRef::new("in-a"));
        let mut b = TimeEntry::started(at(10, 0));
        b.targets
            .push(SyncTarget::new(AccountId::LOCAL, SyncMode::ClockInOut));
        assert_eq!(
            edit_impact(&b, &b, std::slice::from_ref(&a)),
            [EntryChange {
                id: a.id,
                start: at(9, 0),
                end: Some(at(10, 0))
            }]
        );
        // Hour entries may overlap.
        let mut h = TimeEntry::started(at(10, 0));
        h.targets
            .push(SyncTarget::new(AccountId::LOCAL, SyncMode::HourEntry));
        assert_eq!(edit_impact(&h, &h, &[a]), Vec::new());
        // A clock-mode start inside an hour entry does not split it.
        let mut hour_neighbour = TimeEntry::started(at(9, 0));
        hour_neighbour
            .targets
            .push(SyncTarget::new(AccountId::LOCAL, SyncMode::HourEntry));
        assert_eq!(edit_impact(&b, &b, &[hour_neighbour]), Vec::new());
    }
}
