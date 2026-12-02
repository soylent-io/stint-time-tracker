//! Domain model: accounts, catalog, time entries and their per-provider sync targets.
//!
//! Entries store client, project and activity by **name** and belong to no account.
//! Each provider an entry is synced to has one [`SyncTarget`] with that provider's
//! remote ids, catalog ids and sync state.

use std::collections::BTreeMap;
use std::fmt;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Local id of a configured provider connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct AccountId(pub Uuid);

impl AccountId {
    /// Owner of the user-managed catalog used in local-only mode.
    pub const LOCAL: Self = Self(Uuid::nil());

    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for AccountId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for AccountId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Local id of a time entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EntryId(pub Uuid);

impl EntryId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for EntryId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for EntryId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Provider implementation key, e.g. `"jibble"`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ProviderKind(pub String);

impl ProviderKind {
    pub fn new(kind: impl Into<String>) -> Self {
        Self(kind.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ProviderKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Who the credentials belong to, as reported by the provider.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    pub person: String,
    pub organization: String,
    /// Organization policies or role limits that may block syncing (shown when
    /// connecting and in settings).
    #[serde(default)]
    pub warnings: Vec<String>,
    /// Organizations to pick from before saving, when the credentials reach
    /// several. The pick is saved as credential [`ORGANIZATION_KEY`]; empty
    /// once chosen.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub organizations: Vec<OrganizationChoice>,
}

/// Credential key holding the organization picked from
/// [`Identity::organizations`].
pub const ORGANIZATION_KEY: &str = "organization";

/// One organization offered by [`Identity::organizations`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrganizationChoice {
    pub id: String,
    pub name: String,
    /// [`Identity::warnings`] once this organization is picked.
    #[serde(default)]
    pub warnings: Vec<String>,
}

impl fmt::Display for OrganizationChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

/// One configured provider connection. The secret lives in the OS keychain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub id: AccountId,
    pub kind: ProviderKind,
    /// Provider name for display, e.g. "Jibble".
    pub display_name: String,
    pub identity: Identity,
    pub default_sync_mode: SyncMode,
    /// Set when the provider rejected the credentials; syncing pauses.
    pub needs_attention: Option<String>,
    pub created_at: Timestamp,
}

/// How an entry is recorded at the provider.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SyncMode {
    /// A timer that runs at the provider (start/stop).
    #[default]
    Timer,
    /// Jibble: `In` / `Out` punches.
    ClockInOut,
    /// Jibble: one hour entry (date + duration) created on stop.
    HourEntry,
}

impl SyncMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Timer => "timer",
            Self::ClockInOut => "clock_in_out",
            Self::HourEntry => "hour_entry",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        [Self::Timer, Self::ClockInOut, Self::HourEntry]
            .into_iter()
            .find(|m| m.as_str() == s)
    }
}

impl fmt::Display for SyncMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Timer => "Timer",
            Self::ClockInOut => "Clock in/out",
            Self::HourEntry => "Hour entry",
        })
    }
}

/// Sync state of one entry at one provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SyncState {
    Synced,
    /// Queued changes not yet accepted by the provider.
    Pending,
    /// The provider rejected a change; retries stopped until the user acts.
    Failed {
        error: String,
    },
    /// Changed locally while this provider was not current.
    Outdated,
    /// Deleted locally while this provider was not current.
    PendingDelete,
}

impl SyncState {
    pub fn is_synced(&self) -> bool {
        matches!(self, Self::Synced)
    }

    pub fn error(&self) -> Option<&str> {
        match self {
            Self::Failed { error } => Some(error),
            _ => None,
        }
    }

    pub(crate) fn code(&self) -> &'static str {
        match self {
            Self::Synced => "synced",
            Self::Pending => "pending",
            Self::Failed { .. } => "failed",
            Self::Outdated => "outdated",
            Self::PendingDelete => "pending_delete",
        }
    }

    pub(crate) fn from_code(code: &str, error: Option<String>) -> Self {
        match code {
            "synced" => Self::Synced,
            "failed" => Self::Failed {
                error: error.unwrap_or_default(),
            },
            "outdated" => Self::Outdated,
            "pending_delete" => Self::PendingDelete,
            _ => Self::Pending,
        }
    }
}

/// Provider-specific ids of a synced entry. `key` matches pulled entries to
/// local targets (e.g. Jibble's `In` punch id); `extra` holds the rest
/// (e.g. the `Out` punch id).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteRef {
    pub key: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, String>,
}

impl RemoteRef {
    pub fn new(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            extra: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn with(mut self, name: &str, value: impl Into<String>) -> Self {
        self.extra.insert(name.to_owned(), value.into());
        self
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.extra.get(name).map(String::as_str)
    }
}

/// An entry's state at one provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncTarget {
    pub account_id: AccountId,
    /// `None` until the provider accepted the entry.
    pub remote: Option<RemoteRef>,
    pub sync_mode: SyncMode,
    /// Ids in that provider's catalog, matched by name.
    pub client_id: Option<String>,
    pub project_id: Option<String>,
    pub activity_id: Option<String>,
    pub state: SyncState,
    /// Set by the sync engine while sending one queued operation: the same on
    /// every retry of that operation, different for any other. Providers derive
    /// idempotent ids from it (e.g. Jibble punch ids). Not stored.
    #[serde(skip)]
    pub request_key: String,
    /// Set by the sync engine when an earlier attempt of this operation got
    /// no definite answer (kept in the queue, so also after a restart): the
    /// provider looks for what that attempt may have made before writing
    /// again. Not stored with the entry.
    #[serde(skip)]
    pub outcome_unknown: bool,
}

impl SyncTarget {
    pub fn new(account_id: AccountId, sync_mode: SyncMode) -> Self {
        Self {
            account_id,
            remote: None,
            sync_mode,
            client_id: None,
            project_id: None,
            activity_id: None,
            state: SyncState::Pending,
            request_key: String::new(),
            outcome_unknown: false,
        }
    }

    /// This target as for an entry the provider does not have (e.g. to create
    /// it again after it was deleted there).
    #[must_use]
    pub fn without_remote(&self) -> Self {
        Self {
            remote: None,
            ..self.clone()
        }
    }
}

/// Names match ignoring case and surrounding spaces.
pub fn same_name(a: &str, b: &str) -> bool {
    // Char-wise, without allocating: called for every catalog item.
    fn fold(s: &str) -> impl Iterator<Item = char> + '_ {
        s.trim().chars().flat_map(char::to_lowercase)
    }
    fold(a).eq(fold(b))
}

/// A provider's color for a project or client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    /// `#RRGGBB` (either case, surrounding spaces ignored); `None` for
    /// anything else.
    pub fn parse(s: &str) -> Option<Self> {
        let hex = s.trim().strip_prefix('#')?;
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
        Some(Self {
            r: byte(0)?,
            g: byte(2)?,
            b: byte(4)?,
        })
    }
}

/// `#rrggbb`.
impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

/// A client in a provider's catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Client {
    pub id: String,
    pub name: String,
    pub archived: bool,
    #[serde(default)]
    pub color: Option<Rgb>,
}

/// A project, optionally belonging to a client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub client_id: Option<String>,
    pub archived: bool,
    #[serde(default)]
    pub color: Option<Rgb>,
}

/// An activity (Jibble) or task (Clockify). Project-scoped when `project_id` is set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Activity {
    pub id: String,
    pub name: String,
    pub project_id: Option<String>,
    pub archived: bool,
}

/// A provider's clients, projects, activities and break types.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Catalog {
    pub clients: Vec<Client>,
    pub projects: Vec<Project>,
    pub activities: Vec<Activity>,
    pub break_types: Vec<BreakType>,
}

impl Catalog {
    /// The catalog without archived items, for selectors.
    #[must_use]
    pub fn active(&self) -> Self {
        Self {
            clients: self
                .clients
                .iter()
                .filter(|c| !c.archived)
                .cloned()
                .collect(),
            projects: self
                .projects
                .iter()
                .filter(|p| !p.archived)
                .cloned()
                .collect(),
            activities: self
                .activities
                .iter()
                .filter(|a| !a.archived)
                .cloned()
                .collect(),
            break_types: self.break_types.clone(),
        }
    }

    /// Same items regardless of order (the store sorts by name, providers
    /// return API order).
    pub fn same_items(&self, other: &Self) -> bool {
        fn sorted<T: Clone, K: Ord>(v: &[T], key: impl Fn(&T) -> K) -> Vec<T> {
            let mut v = v.to_vec();
            v.sort_by_key(key);
            v
        }
        sorted(&self.clients, |c| c.id.clone()) == sorted(&other.clients, |c| c.id.clone())
            && sorted(&self.projects, |p| p.id.clone()) == sorted(&other.projects, |p| p.id.clone())
            && sorted(&self.activities, |a| a.id.clone())
                == sorted(&other.activities, |a| a.id.clone())
            && sorted(&self.break_types, |b| b.id.clone())
                == sorted(&other.break_types, |b| b.id.clone())
    }

    /// The client with this name (ignoring case and surrounding spaces).
    pub fn client_by_name(&self, name: &str) -> Option<&Client> {
        self.clients.iter().find(|c| same_name(&c.name, name))
    }

    /// The project with this name (ignoring case and surrounding spaces).
    pub fn project_by_name(&self, name: &str) -> Option<&Project> {
        self.projects.iter().find(|p| same_name(&p.name, name))
    }

    pub fn client(&self, id: &str) -> Option<&Client> {
        self.clients.iter().find(|c| c.id == id)
    }

    pub fn client_name(&self, id: &str) -> Option<&str> {
        self.client(id).map(|c| c.name.as_str())
    }

    pub fn project(&self, id: &str) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }

    pub fn activity_name(&self, id: &str) -> Option<&str> {
        self.activities
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.name.as_str())
    }
}

/// Provider-defined break type, cached with the catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BreakType {
    pub id: String,
    pub name: String,
    pub planned_minutes: Option<u32>,
    pub paid: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntryKind {
    #[default]
    Work,
    Break {
        break_type: Option<String>,
    },
}

/// A tracked span of time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeEntry {
    pub id: EntryId,
    pub kind: EntryKind,
    pub start: Timestamp,
    /// `None` while running.
    pub end: Option<Timestamp>,
    pub client: Option<String>,
    pub project: Option<String>,
    pub activity: Option<String>,
    pub description: String,
    pub updated_at: Timestamp,
    /// Deleted locally; kept as a tombstone until no provider has it.
    pub deleted: bool,
    pub targets: Vec<SyncTarget>,
}

impl TimeEntry {
    /// A new running work entry.
    pub fn started(start: Timestamp) -> Self {
        Self {
            id: EntryId::new(),
            kind: EntryKind::Work,
            start,
            end: None,
            client: None,
            project: None,
            activity: None,
            description: String::new(),
            updated_at: start,
            deleted: false,
            targets: Vec::new(),
        }
    }

    pub fn is_break(&self) -> bool {
        matches!(self.kind, EntryKind::Break { .. })
    }

    pub fn is_running(&self) -> bool {
        self.end.is_none() && !self.deleted
    }

    pub fn target(&self, account: AccountId) -> Option<&SyncTarget> {
        self.targets.iter().find(|t| t.account_id == account)
    }

    pub fn target_mut(&mut self, account: AccountId) -> Option<&mut SyncTarget> {
        self.targets.iter_mut().find(|t| t.account_id == account)
    }

    /// The fields a user edits; equal means nothing to sync.
    pub fn same_content(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.start == other.start
            && self.end == other.end
            && self.client == other.client
            && self.project == other.project
            && self.activity == other.activity
            && self.description == other.description
    }
}

#[cfg(test)]
mod tests {
    use jiff::SignedDuration;

    use super::*;

    #[test]
    fn rgb_parse() {
        let c = Rgb::parse("#8BC34A").unwrap();
        assert_eq!((c.r, c.g, c.b), (0x8b, 0xc3, 0x4a));
        assert_eq!(
            Rgb::parse(" #ef5350 "),
            Some(Rgb {
                r: 0xef,
                g: 0x53,
                b: 0x50
            })
        );
        assert_eq!(c.to_string(), "#8bc34a");
        for bad in [
            "",
            "#",
            "#fff",
            "8BC34A",
            "#8BC34G",
            "red",
            "#8BC34A00",
            "#ü1234",
        ] {
            assert_eq!(Rgb::parse(bad), None, "{bad:?}");
        }
    }

    use crate::store::tests::{CHRONO_ENTRY_JSON, at};

    #[test]
    fn entry_round_trips_through_json() {
        let mut entry = TimeEntry::started(at(9, 0));
        entry.end = Some(at(10, 30));
        entry.project = Some("Website".into());
        entry.kind = EntryKind::Break {
            break_type: Some("lunch".into()),
        };
        let mut target = SyncTarget::new(AccountId::new(), SyncMode::ClockInOut);
        target.remote = Some(RemoteRef::new("in-1").with("out", "out-1"));
        target.state = SyncState::Failed {
            error: "locked".into(),
        };
        entry.targets.push(target);

        let json = serde_json::to_string(&entry).unwrap();
        let back: TimeEntry = serde_json::from_str(&json).unwrap();
        assert_eq!(back, entry);
        assert_eq!(
            back.targets[0].remote.as_ref().unwrap().get("out"),
            Some("out-1")
        );
    }

    #[test]
    fn entry_reads_chrono_json() {
        let entry: TimeEntry = serde_json::from_str(CHRONO_ENTRY_JSON).unwrap();
        assert_eq!(entry.start, at(9, 0));
        assert_eq!(
            entry.end,
            Some(at(10, 30) + SignedDuration::from_millis(123))
        );
        assert_eq!(
            entry.updated_at,
            at(10, 30) + SignedDuration::from_nanos(123_456_789)
        );
        let micros: Timestamp = serde_json::from_str("\"2026-11-02T09:00:00.123456Z\"").unwrap();
        assert_eq!(micros, at(9, 0) + SignedDuration::from_micros(123_456));
        // Re-serialized entries read back unchanged.
        let json = serde_json::to_string(&entry).unwrap();
        assert_eq!(serde_json::from_str::<TimeEntry>(&json).unwrap(), entry);
    }

    #[test]
    fn sync_mode_codes_round_trip() {
        for mode in [SyncMode::Timer, SyncMode::ClockInOut, SyncMode::HourEntry] {
            assert_eq!(SyncMode::parse(mode.as_str()), Some(mode));
        }
        assert_eq!(SyncMode::parse("nope"), None);
    }

    #[test]
    fn sync_state_codes_round_trip() {
        for state in [
            SyncState::Synced,
            SyncState::Pending,
            SyncState::Failed { error: "x".into() },
            SyncState::Outdated,
            SyncState::PendingDelete,
        ] {
            let error = state.error().map(str::to_owned);
            assert_eq!(SyncState::from_code(state.code(), error), state);
        }
    }

    #[test]
    fn active_catalog_drops_archived() {
        let catalog = Catalog {
            clients: vec![
                Client {
                    id: "c1".into(),
                    name: "Acme".into(),
                    archived: false,
                    color: None,
                },
                Client {
                    id: "c2".into(),
                    name: "Old".into(),
                    archived: true,
                    color: None,
                },
            ],
            projects: vec![Project {
                id: "p1".into(),
                name: "Gone".into(),
                client_id: None,
                archived: true,
                color: None,
            }],
            activities: vec![Activity {
                id: "a1".into(),
                name: "Dev".into(),
                project_id: None,
                archived: false,
            }],
            break_types: vec![],
        };
        let active = catalog.active();
        assert_eq!(active.clients.len(), 1);
        assert_eq!(active.projects, Vec::new());
        assert_eq!(active.activities.len(), 1);
        // Names of archived items still resolve for existing entries.
        assert_eq!(catalog.client_name("c2"), Some("Old"));
    }

    #[test]
    fn same_items_ignores_order() {
        let acme = Client {
            id: "a".into(),
            name: "A".into(),
            archived: false,
            color: None,
        };
        let beta = Client {
            id: "b".into(),
            name: "B".into(),
            archived: false,
            color: None,
        };
        let one = Catalog {
            clients: vec![acme.clone(), beta.clone()],
            ..Catalog::default()
        };
        let two = Catalog {
            clients: vec![beta, acme.clone()],
            ..Catalog::default()
        };
        assert!(one.same_items(&two));
        let three = Catalog {
            clients: vec![acme],
            ..Catalog::default()
        };
        assert!(!one.same_items(&three));
    }

    #[test]
    fn same_content_ignores_sync_fields() {
        let a = TimeEntry::started(at(9, 0));
        let mut b = a.clone();
        b.updated_at = at(12, 0);
        b.targets
            .push(SyncTarget::new(AccountId::new(), SyncMode::Timer));
        assert!(a.same_content(&b));
        b.description = "x".into();
        assert!(!a.same_content(&b));
    }
}
