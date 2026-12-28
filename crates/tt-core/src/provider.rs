//! The provider trait: the only way core talks to a time-tracking service.
//!
//! # Contract
//!
//! - **Caller.** Only the sync engine calls providers. The UI never does; it reads
//!   the local store.
//! - **Ordering.** For one entry, calls arrive in the order the user made the
//!   changes (`start` before `stop`, `create` before `update`). Calls for
//!   different entries may interleave.
//! - **Idempotency.** A call may be retried after a timeout whose outcome is
//!   unknown. Writes must be idempotent: reuse ids generated before the first
//!   attempt (e.g. client-generated punch ids) and treat "already exists" as
//!   success. `delete` of something already gone succeeds.
//! - **Errors.** Every failure is a [`ProviderError`]; its [`ErrorClass`] decides
//!   what the engine does: retry with backoff, mark the entry failed, or mark the
//!   account as needing attention. A network-level failure (DNS, connect, TLS,
//!   timeout) must be [`ProviderError::Network`]; any HTTP response proves the
//!   host is reachable and must map to one of the other variants.
//! - **Lost answers.** When an earlier attempt of a write got no definite
//!   answer ([`ProviderError::outcome_unknown`]), the engine sets
//!   [`SyncTarget::outcome_unknown`], also after an app restart. A provider
//!   without client-chosen ids must then look for the entry the lost attempt
//!   may have made before writing again.
//! - **Rate limits.** A used-up quota is [`ProviderError::RateLimited`]; the
//!   engine then sends nothing to the account until it resets.
//! - **Auth.** Providers refresh tokens themselves (once per 401) and only report
//!   [`ProviderError::Auth`] when the refresh does not help.
//! - **Secrets.** Error messages must never contain credentials or tokens.

use std::collections::BTreeMap;
use std::fmt;

use async_trait::async_trait;
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use crate::model::{
    Catalog, EntryId, EntryKind, Identity, RemoteRef, SyncMode, SyncTarget, TimeEntry,
};

/// Wait after a rate limit that names no reset time.
pub const DEFAULT_RATE_LIMIT_WAIT: SignedDuration = SignedDuration::from_mins(1);
/// Bounds of a rate-limit wait: a reset now still waits a moment (so a push
/// is scheduled), and a bogus far reset does not stop sync for days.
const RATE_LIMIT_WAIT_RANGE: (SignedDuration, SignedDuration) =
    (SignedDuration::from_secs(1), SignedDuration::from_hours(24));

/// A time as most services take it: UTC, whole seconds, `Z`
/// (e.g. `2026-01-01T09:00:00Z`).
pub fn wire_time(t: Timestamp) -> String {
    t.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// `t` without its fraction of a second, as most services store it.
pub fn whole_seconds(t: Timestamp) -> Timestamp {
    Timestamp::from_second(t.as_second()).unwrap_or(t)
}

/// Credential values entered by the user, keyed by [`CredentialField::key`].
/// `Debug` prints only the keys, so credentials never reach logs.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Credentials(pub BTreeMap<String, String>);

impl Credentials {
    pub fn new() -> Self {
        Self::default()
    }
}

impl fmt::Debug for Credentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.0.keys()).finish()?;
        f.write_str(" (values redacted)")
    }
}

impl std::ops::Deref for Credentials {
    type Target = BTreeMap<String, String>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for Credentials {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<const N: usize> From<[(String, String); N]> for Credentials {
    fn from(pairs: [(String, String); N]) -> Self {
        Self(BTreeMap::from(pairs))
    }
}

/// A half-open UTC range `[start, end)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DateRange {
    pub start: Timestamp,
    pub end: Timestamp,
}

impl DateRange {
    pub fn new(start: Timestamp, end: Timestamp) -> Self {
        Self { start, end }
    }

    pub fn contains(&self, t: Timestamp) -> bool {
        self.start <= t && t < self.end
    }

    /// A span from `start` to `end` (`None` = running) overlaps the range.
    pub fn overlaps(&self, start: Timestamp, end: Option<Timestamp>) -> bool {
        start < self.end && end.is_none_or(|end| end > self.start)
    }

    /// A finished span lies completely inside the range.
    pub fn encloses(&self, start: Timestamp, end: Option<Timestamp>) -> bool {
        start >= self.start && end.is_some_and(|end| end <= self.end)
    }
}

/// Fields the provider forces on every entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RequiredField {
    Project,
    Activity,
    Description,
}

/// What a provider supports. The UI hides or disables controls from these flags;
/// core rejects unsupported operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)]
pub struct Capabilities {
    pub backdated_start: bool,
    pub running_timer: bool,
    pub edit: bool,
    pub delete: bool,
    pub clients: bool,
    pub activities: bool,
    /// First entry is the default.
    pub sync_modes: Vec<SyncMode>,
    pub required_fields: Vec<RequiredField>,
    /// An ended entry can be made running again via `update`.
    pub reopen: bool,
    /// Whether breaks can be recorded; break types come with the catalog.
    pub breaks: bool,
    pub max_description_len: Option<usize>,
}

impl Default for Capabilities {
    /// Everything supported, one timer mode, nothing required.
    fn default() -> Self {
        Self {
            backdated_start: true,
            running_timer: true,
            edit: true,
            delete: true,
            clients: true,
            activities: true,
            sync_modes: vec![SyncMode::Timer],
            required_fields: Vec::new(),
            reopen: true,
            breaks: true,
            max_description_len: None,
        }
    }
}

/// One credential input in the setup dialog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CredentialField {
    pub key: String,
    pub label: String,
    /// Masked in the UI.
    pub secret: bool,
    /// A web address (the keyboard for it on phones).
    pub url: bool,
}

/// Static onboarding information (no network).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupInfo {
    pub display_name: String,
    /// Steps to create credentials, shown in order.
    pub steps: Vec<String>,
    /// Where credentials are created.
    pub credentials_url: Option<String>,
    pub fields: Vec<CredentialField>,
}

/// An entry as the provider has it, returned by [`Provider::list`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteEntry {
    pub remote: RemoteRef,
    pub sync_mode: SyncMode,
    pub kind: EntryKind,
    pub start: Timestamp,
    pub end: Option<Timestamp>,
    pub client_id: Option<String>,
    pub project_id: Option<String>,
    pub activity_id: Option<String>,
    pub description: String,
    /// Archived/deleted at the provider (reported so foreign deletions can win).
    pub deleted: bool,
    /// Provider person id of whoever changed it last, when known.
    pub modified_by: Option<String>,
    /// Falls in an approved or locked period.
    pub locked: bool,
}

impl RemoteEntry {
    /// The remote version of a local entry as stored under `remote`.
    pub fn from_local(entry: &TimeEntry, target: &SyncTarget, remote: RemoteRef) -> Self {
        Self {
            remote,
            sync_mode: target.sync_mode,
            kind: entry.kind.clone(),
            start: entry.start,
            end: entry.end,
            client_id: target.client_id.clone(),
            project_id: target.project_id.clone(),
            activity_id: target.activity_id.clone(),
            description: entry.description.clone(),
            deleted: false,
            modified_by: None,
            locked: false,
        }
    }
}

/// Another local entry an edit also changes (e.g. Jibble shared punches).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryChange {
    pub id: EntryId,
    pub start: Timestamp,
    pub end: Option<Timestamp>,
}

/// What the engine does with a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorClass {
    /// Retry with backoff.
    Retryable,
    /// Mark the entry failed until the user retries or edits it.
    NonRetryable,
    /// Mark the account as needing attention and pause syncing.
    Auth,
}

/// A provider failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderError {
    /// No HTTP response: DNS, connect, TLS or timeout.
    Network(String),
    /// HTTP response that may succeed later: 5xx, 408.
    Service { status: u16, message: String },
    /// The request quota is used up (429 or the service's own signal). Sync
    /// waits `retry_after` (one minute when `None`).
    RateLimited {
        retry_after: Option<SignedDuration>,
        message: String,
    },
    /// HTTP response rejecting the request: other 4xx.
    Rejected { status: u16, message: String },
    /// Credentials rejected after the provider's own refresh attempt.
    Auth(String),
    /// The provider does not support the operation.
    Unsupported(&'static str),
}

impl ProviderError {
    /// Maps an HTTP error status to an error.
    pub fn from_status(status: u16, message: impl Into<String>) -> Self {
        let message = message.into();
        match status {
            401 => Self::Auth(message),
            429 => Self::RateLimited {
                retry_after: None,
                message,
            },
            408 | 500..=599 => Self::Service { status, message },
            _ => Self::Rejected { status, message },
        }
    }

    pub fn class(&self) -> ErrorClass {
        match self {
            Self::Network(_) | Self::Service { .. } | Self::RateLimited { .. } => {
                ErrorClass::Retryable
            }
            Self::Rejected { .. } | Self::Unsupported(_) => ErrorClass::NonRetryable,
            Self::Auth(_) => ErrorClass::Auth,
        }
    }

    /// No response arrived, so the provider may be unreachable.
    pub fn is_network(&self) -> bool {
        matches!(self, Self::Network(_))
    }

    /// The request may have been carried out although no answer said so (no
    /// response, or a server error): a retry must check before writing again.
    pub fn outcome_unknown(&self) -> bool {
        matches!(
            self,
            Self::Network(_)
                | Self::Service {
                    status: 500..=599,
                    ..
                }
        )
    }

    /// How long sync waits after this rate limit (`None`: not one), between
    /// one second and one day.
    pub fn rate_limit_wait(&self) -> Option<SignedDuration> {
        let (min, max) = RATE_LIMIT_WAIT_RANGE;
        match self {
            Self::RateLimited { retry_after, .. } => Some(
                retry_after
                    .unwrap_or(DEFAULT_RATE_LIMIT_WAIT)
                    .clamp(min, max),
            ),
            _ => None,
        }
    }

    /// The text shown to the user.
    pub fn message(&self) -> &str {
        match self {
            Self::Network(m)
            | Self::Service { message: m, .. }
            | Self::RateLimited { message: m, .. }
            | Self::Rejected { message: m, .. }
            | Self::Auth(m) => m,
            Self::Unsupported(what) => what,
        }
    }
}

impl fmt::Display for ProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network(m) => write!(f, "network error: {m}"),
            Self::Service { status, message } => write!(f, "service error ({status}): {message}"),
            Self::RateLimited { message, .. } => write!(f, "rate limited: {message}"),
            Self::Rejected { status, message } => write!(f, "rejected ({status}): {message}"),
            Self::Auth(m) => write!(f, "credentials rejected: {m}"),
            Self::Unsupported(what) => write!(f, "not supported: {what}"),
        }
    }
}

impl std::error::Error for ProviderError {}

pub type Result<T> = std::result::Result<T, ProviderError>;

/// The default [`Provider::matches_local`]: kind, times to the second,
/// description and catalog ids equal.
pub fn same_entry(local: &TimeEntry, target: &SyncTarget, remote: &RemoteEntry) -> bool {
    let secs = |t: Timestamp| t.as_second();
    local.kind == remote.kind
        && secs(local.start) == secs(remote.start)
        && local.end.map(secs) == remote.end.map(secs)
        && local.description == remote.description
        && (remote.client_id.is_none() || target.client_id == remote.client_id)
        && target.project_id == remote.project_id
        && target.activity_id == remote.activity_id
}

/// A time-tracking service. See the module docs for the contract.
///
/// Write methods get the entry and the provider's own [`SyncTarget`] (remote
/// ids, sync mode, catalog ids matched by name).
#[async_trait]
pub trait Provider: Send + Sync {
    fn capabilities(&self) -> Capabilities;

    /// Onboarding steps, credentials link and fields. Static, no network.
    fn setup_info(&self) -> SetupInfo;

    /// Checks the credentials and returns who they belong to.
    async fn verify(&self) -> Result<Identity>;

    /// Cheapest reachability check. Default: [`Provider::verify`].
    async fn ping(&self) -> Result<()> {
        self.verify().await.map(|_| ())
    }

    async fn catalog(&self) -> Result<Catalog>;

    /// Starts a running entry.
    async fn start(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef>;

    /// Ends the running entry at `entry.end`.
    async fn stop(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef>;

    /// Whether [`Provider::switch`] sends a switch as one request. Only then
    /// does core pair a queued stop with the start that follows it. Default:
    /// `false`.
    fn has_switch(&self) -> bool {
        false
    }

    /// Ends `stopped` and starts `started` at the same instant as one request
    /// (e.g. Jibble's single `In`). Called only when [`Provider::has_switch`]
    /// is true. Must be idempotent like the calls it replaces.
    async fn switch(
        &self,
        _stopped: &TimeEntry,
        _stopped_target: &SyncTarget,
        _started: &TimeEntry,
        _started_target: &SyncTarget,
    ) -> Result<(RemoteRef, RemoteRef)> {
        Err(ProviderError::Unsupported("switch"))
    }

    /// Creates a completed (or, for catch-up, running) entry.
    async fn create(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef>;

    /// Changes a synced entry from `before` to `after`. When the change
    /// restores local data after a pull, `before` is the provider's current
    /// version and its target for this account holds the ids the provider has
    /// now, so punches or records made elsewhere can be undone.
    async fn update(
        &self,
        before: &TimeEntry,
        after: &TimeEntry,
        target: &SyncTarget,
    ) -> Result<RemoteRef>;

    async fn delete(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<()>;

    /// Every entry overlapping the UTC `range` (all pages), including ones the
    /// provider reports as deleted. Core treats a synced entry fully inside
    /// the range that is missing here as deleted at the provider and creates
    /// it again, so a provider that filters by local dates must widen its
    /// query to cover the whole UTC range.
    async fn list(&self, range: DateRange) -> Result<Vec<RemoteEntry>>;

    /// Other local entries an edit also changes. Pure, no network. Default: none.
    fn edit_impact(
        &self,
        _before: &TimeEntry,
        _after: &TimeEntry,
        _neighbours: &[TimeEntry],
    ) -> Vec<EntryChange> {
        Vec::new()
    }

    /// Whether the remote version shows the same entry as the local one (no
    /// update needed). Default: kind, times (to the second, as most services
    /// store them), description and catalog ids equal. Providers that keep
    /// less (e.g. a date and duration) compare only that.
    fn matches_local(&self, local: &TimeEntry, target: &SyncTarget, remote: &RemoteEntry) -> bool {
        same_entry(local, target, remote)
    }

    /// The remote version was made by someone else or is locked, so it wins
    /// over local data. Default: `false`.
    fn is_foreign_change(&self, _remote: &RemoteEntry) -> bool {
        false
    }

    /// Entries in `mode` exist only locally while they run (e.g. Jibble hour
    /// entries are created when they stop): core sends no `start` for them and
    /// `stop` creates them. Default: `false`.
    fn runs_locally(&self, _mode: SyncMode) -> bool {
        false
    }

    /// Whether entries in `mode` may overlap at the provider (a punch
    /// timeline cannot). An edit that overlaps another entry in a mode that
    /// cannot is refused. Default: `true`.
    fn allows_overlap(&self, _mode: SyncMode) -> bool {
        true
    }

    /// Sync mode for entries sent by catch-up sync. Default: the account default.
    fn backfill_sync_mode(&self, account_default: SyncMode) -> SyncMode {
        account_default
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_codes_map_to_classes() {
        for (status, class) in [
            (400, ErrorClass::NonRetryable),
            (401, ErrorClass::Auth),
            (403, ErrorClass::NonRetryable),
            (404, ErrorClass::NonRetryable),
            (408, ErrorClass::Retryable),
            (409, ErrorClass::NonRetryable),
            (429, ErrorClass::Retryable),
            (500, ErrorClass::Retryable),
            (503, ErrorClass::Retryable),
        ] {
            assert_eq!(
                ProviderError::from_status(status, "x").class(),
                class,
                "{status}"
            );
        }
        assert_eq!(
            ProviderError::Network("dns".into()).class(),
            ErrorClass::Retryable
        );
        assert!(ProviderError::Network("dns".into()).is_network());
        assert!(!ProviderError::from_status(503, "x").is_network());
        assert!(matches!(
            ProviderError::from_status(429, "x"),
            ProviderError::RateLimited {
                retry_after: None,
                ..
            }
        ));
    }

    #[test]
    fn rate_limit_waits_are_bounded() {
        let wait = |secs: Option<i64>| {
            ProviderError::RateLimited {
                retry_after: secs.map(SignedDuration::from_secs),
                message: "x".into(),
            }
            .rate_limit_wait()
        };
        assert_eq!(wait(None), Some(DEFAULT_RATE_LIMIT_WAIT));
        assert_eq!(wait(Some(90)), Some(SignedDuration::from_secs(90)));
        assert_eq!(wait(Some(0)), Some(SignedDuration::from_secs(1)));
        assert_eq!(wait(Some(i64::MAX)), Some(SignedDuration::from_hours(24)));
        assert_eq!(ProviderError::from_status(503, "x").rate_limit_wait(), None);
    }

    #[test]
    fn outcome_unknown_only_without_a_definite_answer() {
        assert!(ProviderError::Network("timeout".into()).outcome_unknown());
        for status in [500, 502, 503] {
            assert!(ProviderError::from_status(status, "x").outcome_unknown());
        }
        for status in [400, 401, 404, 408, 409, 429] {
            assert!(
                !ProviderError::from_status(status, "x").outcome_unknown(),
                "{status}"
            );
        }
    }

    #[test]
    fn wire_times_are_whole_utc_seconds() {
        let t: Timestamp = "2026-01-01T09:00:00.75+01:00".parse().unwrap();
        assert_eq!(wire_time(t), "2026-01-01T08:00:00Z");
        assert_eq!(whole_seconds(t), "2026-01-01T08:00:00Z".parse().unwrap());
    }

    #[test]
    fn range_is_half_open() {
        let a: Timestamp = "2026-01-01T00:00:00Z".parse().unwrap();
        let b: Timestamp = "2026-01-02T00:00:00Z".parse().unwrap();
        let range = DateRange::new(a, b);
        assert!(range.contains(a));
        assert!(!range.contains(b));
    }

    /// A minimal implementation proves the trait is object-safe and the
    /// defaults compile.
    struct Minimal;

    #[async_trait]
    impl Provider for Minimal {
        fn capabilities(&self) -> Capabilities {
            Capabilities::default()
        }
        fn setup_info(&self) -> SetupInfo {
            SetupInfo {
                display_name: "Minimal".into(),
                steps: vec![],
                credentials_url: None,
                fields: vec![],
            }
        }
        async fn verify(&self) -> Result<Identity> {
            Ok(Identity::default())
        }
        async fn catalog(&self) -> Result<Catalog> {
            Ok(Catalog::default())
        }
        async fn start(&self, e: &TimeEntry, _: &SyncTarget) -> Result<RemoteRef> {
            Ok(RemoteRef::new(e.id.to_string()))
        }
        async fn stop(&self, e: &TimeEntry, _: &SyncTarget) -> Result<RemoteRef> {
            Ok(RemoteRef::new(e.id.to_string()))
        }
        async fn create(&self, e: &TimeEntry, _: &SyncTarget) -> Result<RemoteRef> {
            Ok(RemoteRef::new(e.id.to_string()))
        }
        async fn update(&self, _: &TimeEntry, e: &TimeEntry, _: &SyncTarget) -> Result<RemoteRef> {
            Ok(RemoteRef::new(e.id.to_string()))
        }
        async fn delete(&self, _: &TimeEntry, _: &SyncTarget) -> Result<()> {
            Ok(())
        }
        async fn list(&self, _: DateRange) -> Result<Vec<RemoteEntry>> {
            Ok(vec![])
        }
    }

    #[test]
    fn default_match_ignores_sub_second_differences() {
        let start: Timestamp = "2026-01-01T09:00:00.4Z".parse().unwrap();
        let mut local = TimeEntry::started(start);
        local.end = Some(start + jiff::SignedDuration::from_mins(30));
        let target = SyncTarget::new(crate::model::AccountId::new(), SyncMode::Timer);
        let mut remote = RemoteEntry::from_local(&local, &target, RemoteRef::new("r"));
        remote.start = "2026-01-01T09:00:00Z".parse().unwrap();
        assert!(Minimal.matches_local(&local, &target, &remote));
        remote.start = "2026-01-01T09:00:01Z".parse().unwrap();
        assert!(!Minimal.matches_local(&local, &target, &remote));
    }

    #[tokio::test]
    async fn defaults_delegate() {
        let p: Box<dyn Provider> = Box::new(Minimal);
        assert_eq!(p.ping().await, Ok(()));
        assert_eq!(
            p.edit_impact(
                &TimeEntry::started(Timestamp::now()),
                &TimeEntry::started(Timestamp::now()),
                &[]
            ),
            Vec::new()
        );
        assert_eq!(
            p.backfill_sync_mode(SyncMode::HourEntry),
            SyncMode::HourEntry
        );
    }
}
