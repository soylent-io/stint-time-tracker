//! SQLite local store: accounts, catalog cache, time entries, sync targets and
//! the sync queue. The UI reads only from here; the sync engine reconciles it
//! with the current provider in the background.

mod migrate;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::Path;

use jiff::Timestamp;
use rusqlite::types::Type;
use rusqlite::{Connection, Params, Row, params};
use uuid::Uuid;

pub use migrate::LATEST_VERSION;

use crate::model::{
    Account, AccountId, Activity, BreakType, Catalog, Client, EntryId, EntryKind, Project,
    ProviderKind, Rgb, SyncMode, SyncState, SyncTarget, TimeEntry,
};
use crate::provider::DateRange;
use crate::timer::RecentProject;

#[derive(Debug)]
pub enum StoreError {
    Sqlite(rusqlite::Error),
    /// The database was written by a newer app version.
    NewerSchema {
        found: u32,
        supported: u32,
    },
    /// A row could not be decoded.
    Corrupt(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sqlite(e) => write!(f, "database error: {e}"),
            Self::NewerSchema { found, supported } => write!(
                f,
                "the database was created by a newer version of the app (schema {found}, this version supports {supported}); please update the app"
            ),
            Self::Corrupt(what) => write!(f, "database contains invalid data: {what}"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        match e {
            rusqlite::Error::FromSqlConversionFailure(_, _, inner) => {
                Self::Corrupt(inner.to_string())
            }
            e => Self::Sqlite(e),
        }
    }
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// Which entry name a query is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameKind {
    Client,
    Project,
    Activity,
}

/// A queued provider operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Create,
    Start,
    Stop,
    Update,
    Delete,
}

impl Op {
    const ALL: [Self; 5] = [
        Self::Create,
        Self::Start,
        Self::Stop,
        Self::Update,
        Self::Delete,
    ];

    /// `start` for a running entry, `create` for a finished one.
    pub fn for_new(entry: &TimeEntry) -> Self {
        if entry.is_running() {
            Self::Start
        } else {
            Self::Create
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Update => "update",
            Self::Delete => "delete",
        }
    }
}

/// One row of the sync queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueItem {
    pub id: i64,
    pub entry_id: EntryId,
    pub account_id: AccountId,
    pub op: Op,
    /// Entry state before the change (`update`) or the deleted entry (`delete`).
    pub before: Option<TimeEntry>,
    pub attempts: u32,
    pub next_attempt_at: Timestamp,
    pub last_error: Option<String>,
    /// Rejected by the provider; skipped until retried.
    pub failed: bool,
    /// An attempt got no definite answer; it may have been carried out.
    pub outcome_unknown: bool,
}

/// Scheduling fields of a queue row, without its payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueueHead {
    pub id: i64,
    pub entry_id: EntryId,
    pub op: Op,
    pub next_attempt_at: Timestamp,
    pub failed: bool,
}

pub struct Store {
    conn: Connection,
    tx_depth: Cell<u32>,
    /// Queue items being sent right now, per account (not stored).
    sending: RefCell<HashMap<AccountId, Vec<i64>>>,
}

fn ms(t: Timestamp) -> i64 {
    t.as_millisecond()
}

fn from_ms(v: i64) -> Timestamp {
    Timestamp::from_millisecond(v).unwrap_or_default()
}

/// A column value that does not decode.
fn bad(column: usize, e: impl fmt::Display) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(column, Type::Text, e.to_string().into())
}

fn uuid_at(row: &Row<'_>, column: usize) -> rusqlite::Result<Uuid> {
    let s: String = row.get(column)?;
    Uuid::parse_str(&s).map_err(|e| bad(column, format!("id {s}: {e}")))
}

fn json_at<T: serde::de::DeserializeOwned>(row: &Row<'_>, column: usize) -> rusqlite::Result<T> {
    let s: String = row.get(column)?;
    serde_json::from_str(&s).map_err(|e| bad(column, e))
}

fn opt_json_at<T: serde::de::DeserializeOwned>(
    row: &Row<'_>,
    column: usize,
) -> rusqlite::Result<Option<T>> {
    let s: Option<String> = row.get(column)?;
    s.map(|s| serde_json::from_str(&s).map_err(|e| bad(column, e)))
        .transpose()
}

/// A stored color; unreadable text reads as no color.
fn color(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<Rgb>> {
    Ok(row
        .get_ref(column)?
        .as_str_or_null()
        .ok()
        .flatten()
        .and_then(Rgb::parse))
}

fn to_json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

const ACCOUNT_COLS: &str =
    "id, kind, display_name, identity, default_sync_mode, needs_attention, created_ms";
const ENTRY_COLS: &str =
    "id, kind, start_ms, end_ms, client, project, activity, description, deleted, updated_ms";
const QUEUE_COLS: &str = "id, entry_id, account_id, op, payload, attempts, next_attempt_ms, last_error, failed, outcome_unknown";
const CATALOG_TABLES: [&str; 4] = ["clients", "projects", "activities", "break_types"];

fn account_row(r: &Row<'_>) -> rusqlite::Result<Account> {
    Ok(Account {
        id: AccountId(uuid_at(r, 0)?),
        kind: ProviderKind(r.get(1)?),
        display_name: r.get(2)?,
        identity: json_at(r, 3)?,
        default_sync_mode: SyncMode::parse(&r.get::<_, String>(4)?).unwrap_or_default(),
        needs_attention: r.get(5)?,
        created_at: from_ms(r.get(6)?),
    })
}

/// An entry without its targets.
fn entry_row(r: &Row<'_>) -> rusqlite::Result<TimeEntry> {
    Ok(TimeEntry {
        id: EntryId(uuid_at(r, 0)?),
        kind: json_at(r, 1)?,
        start: from_ms(r.get(2)?),
        end: r.get::<_, Option<i64>>(3)?.map(from_ms),
        client: r.get(4)?,
        project: r.get(5)?,
        activity: r.get(6)?,
        description: r.get(7)?,
        deleted: r.get(8)?,
        updated_at: from_ms(r.get(9)?),
        targets: Vec::new(),
    })
}

fn target_row(r: &Row<'_>) -> rusqlite::Result<(EntryId, SyncTarget)> {
    Ok((
        EntryId(uuid_at(r, 0)?),
        SyncTarget {
            account_id: AccountId(uuid_at(r, 1)?),
            remote: opt_json_at(r, 2)?,
            sync_mode: SyncMode::parse(&r.get::<_, String>(3)?).unwrap_or_default(),
            client_id: r.get(4)?,
            project_id: r.get(5)?,
            activity_id: r.get(6)?,
            state: SyncState::from_code(&r.get::<_, String>(7)?, r.get(8)?),
            request_key: String::new(),
            outcome_unknown: false,
        },
    ))
}

fn op_at(r: &Row<'_>, idx: usize) -> rusqlite::Result<Op> {
    let op: String = r.get(idx)?;
    Op::ALL
        .into_iter()
        .find(|o| o.as_str() == op)
        .ok_or_else(|| bad(idx, format!("queue op {op}")))
}

fn queue_row(r: &Row<'_>) -> rusqlite::Result<QueueItem> {
    Ok(QueueItem {
        id: r.get(0)?,
        entry_id: EntryId(uuid_at(r, 1)?),
        account_id: AccountId(uuid_at(r, 2)?),
        op: op_at(r, 3)?,
        before: opt_json_at(r, 4)?,
        attempts: r.get(5)?,
        next_attempt_at: from_ms(r.get(6)?),
        last_error: r.get(7)?,
        failed: r.get(8)?,
        outcome_unknown: r.get(9)?,
    })
}

impl Store {
    /// Opens (creating if needed) the database file and migrates it to the
    /// latest schema. A database from a newer app version is not modified.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let store = Self::init(Connection::open(path)?)?;
        // Only after the version check: switching modes writes the file header.
        store.conn.pragma_update(None, "journal_mode", "WAL")?;
        Ok(store)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        migrate::migrate(&conn)?;
        Ok(Self {
            conn,
            tx_depth: Cell::new(0),
            sending: RefCell::default(),
        })
    }

    pub fn schema_version(&self) -> Result<u32> {
        migrate::version(&self.conn)
    }

    /// Runs `f` in one transaction, rolled back when `f` fails; nested calls
    /// join the outer one.
    pub fn tx<T, E: From<StoreError>>(
        &self,
        f: impl FnOnce(&Self) -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E> {
        let depth = self.tx_depth.get();
        if depth == 0 {
            self.conn
                .execute_batch("BEGIN IMMEDIATE")
                .map_err(StoreError::from)?;
        }
        self.tx_depth.set(depth + 1);
        let result = f(self);
        self.tx_depth.set(depth);
        if depth == 0 {
            let end = if result.is_ok() { "COMMIT" } else { "ROLLBACK" };
            if let Err(e) = self.conn.execute_batch(end) {
                // A failed COMMIT keeps the transaction open; end it, or every
                // later BEGIN fails.
                let _ = self.conn.execute_batch("ROLLBACK");
                if result.is_ok() {
                    return Err(StoreError::from(e).into());
                }
            }
        }
        result
    }

    fn exec(&self, sql: &str, params: impl Params) -> Result<usize> {
        Ok(self.conn.prepare_cached(sql)?.execute(params)?)
    }

    fn rows<T>(
        &self,
        sql: &str,
        params: impl Params,
        f: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<Vec<T>> {
        let mut stmt = self.conn.prepare_cached(sql)?;
        let rows = stmt
            .query_map(params, f)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    fn count(&self, sql: &str, params: impl Params) -> Result<usize> {
        let n: i64 = self
            .conn
            .prepare_cached(sql)?
            .query_row(params, |r| r.get(0))?;
        Ok(usize::try_from(n).unwrap_or(0))
    }

    // ---- accounts ----

    pub fn insert_account(&self, account: &Account) -> Result<()> {
        self.exec(
            "INSERT INTO accounts (id, kind, display_name, identity, default_sync_mode, needs_attention, created_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                account.id.to_string(),
                account.kind.as_str(),
                account.display_name,
                to_json(&account.identity),
                account.default_sync_mode.as_str(),
                account.needs_attention,
                ms(account.created_at),
            ],
        )?;
        Ok(())
    }

    pub fn accounts(&self) -> Result<Vec<Account>> {
        self.rows(
            &format!("SELECT {ACCOUNT_COLS} FROM accounts ORDER BY created_ms, id"),
            [],
            account_row,
        )
    }

    pub fn account(&self, id: AccountId) -> Result<Option<Account>> {
        Ok(self
            .rows(
                &format!("SELECT {ACCOUNT_COLS} FROM accounts WHERE id = ?1"),
                [id.to_string()],
                account_row,
            )?
            .pop())
    }

    pub fn current_account(&self) -> Result<Option<AccountId>> {
        Ok(self
            .rows("SELECT id FROM accounts WHERE is_current = 1", [], |r| {
                uuid_at(r, 0).map(AccountId)
            })?
            .pop())
    }

    /// Makes `id` current; `None` = local-only mode.
    pub fn set_current_account(&self, id: Option<AccountId>) -> Result<()> {
        self.tx(|s| {
            s.exec(
                "UPDATE accounts SET is_current = COALESCE(id = ?1, 0)",
                [id.map(|i| i.to_string())],
            )?;
            Ok(())
        })
    }

    pub fn set_needs_attention(&self, id: AccountId, reason: Option<&str>) -> Result<()> {
        self.exec(
            "UPDATE accounts SET needs_attention = ?2 WHERE id = ?1",
            params![id.to_string(), reason],
        )?;
        Ok(())
    }

    pub fn set_identity(&self, id: AccountId, identity: &crate::model::Identity) -> Result<()> {
        self.exec(
            "UPDATE accounts SET identity = ?2 WHERE id = ?1",
            params![id.to_string(), to_json(identity)],
        )?;
        Ok(())
    }

    pub fn set_default_sync_mode(&self, id: AccountId, mode: SyncMode) -> Result<()> {
        self.exec(
            "UPDATE accounts SET default_sync_mode = ?2 WHERE id = ?1",
            params![id.to_string(), mode.as_str()],
        )?;
        Ok(())
    }

    /// Deletes the account with its catalog, sync targets and queued
    /// operations. Entries stay; tombstones no provider needs any more go.
    pub fn delete_account(&self, id: AccountId) -> Result<()> {
        self.tx(|s| {
            s.clear_catalog(id)?;
            // Targets and queue rows cascade.
            s.exec("DELETE FROM accounts WHERE id = ?1", [id.to_string()])?;
            s.exec(
                "DELETE FROM time_entries WHERE deleted = 1
                 AND NOT EXISTS (SELECT 1 FROM entry_targets t WHERE t.entry_id = time_entries.id)",
                [],
            )?;
            Ok(())
        })
    }

    /// Queued operations per account (all, including failed ones).
    pub fn pending_counts(&self) -> Result<HashMap<AccountId, usize>> {
        let rows = self.rows(
            "SELECT account_id, COUNT(*) FROM sync_queue GROUP BY account_id",
            [],
            |r| Ok((AccountId(uuid_at(r, 0)?), r.get::<_, i64>(1)?)),
        )?;
        Ok(rows
            .into_iter()
            .map(|(a, n)| (a, usize::try_from(n).unwrap_or(0)))
            .collect())
    }

    // ---- catalog ----

    fn clear_catalog(&self, account: AccountId) -> Result<()> {
        for table in CATALOG_TABLES {
            self.exec(
                &format!("DELETE FROM {table} WHERE account_id = ?1"),
                [account.to_string()],
            )?;
        }
        Ok(())
    }

    /// Replaces the cached catalog of `account`.
    pub fn replace_catalog(&self, account: AccountId, catalog: &Catalog) -> Result<()> {
        self.tx(|s| {
            s.clear_catalog(account)?;
            let a = account.to_string();
            for c in &catalog.clients {
                s.exec(
                    "INSERT OR REPLACE INTO clients (account_id, remote_id, name, archived, color) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![a, c.id, c.name, c.archived, c.color.map(|c| c.to_string())],
                )?;
            }
            for p in &catalog.projects {
                s.exec(
                    "INSERT OR REPLACE INTO projects (account_id, remote_id, name, client_id, archived, color) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![a, p.id, p.name, p.client_id, p.archived, p.color.map(|c| c.to_string())],
                )?;
            }
            for x in &catalog.activities {
                s.exec(
                    "INSERT OR REPLACE INTO activities (account_id, remote_id, name, project_id, archived) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![a, x.id, x.name, x.project_id, x.archived],
                )?;
            }
            for b in &catalog.break_types {
                s.exec(
                    "INSERT OR REPLACE INTO break_types (account_id, remote_id, name, planned_minutes, paid) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![a, b.id, b.name, b.planned_minutes, b.paid],
                )?;
            }
            Ok(())
        })
    }

    /// The cached catalog of `account`, archived items included, sorted by name.
    pub fn catalog(&self, account: AccountId) -> Result<Catalog> {
        let a = account.to_string();
        Ok(Catalog {
            clients: self.rows(
                "SELECT remote_id, name, archived, color FROM clients WHERE account_id = ?1 ORDER BY name COLLATE NOCASE",
                [&a],
                |r| Ok(Client { id: r.get(0)?, name: r.get(1)?, archived: r.get(2)?, color: color(r, 3)? }),
            )?,
            projects: self.rows(
                "SELECT remote_id, name, client_id, archived, color FROM projects WHERE account_id = ?1 ORDER BY name COLLATE NOCASE",
                [&a],
                |r| Ok(Project { id: r.get(0)?, name: r.get(1)?, client_id: r.get(2)?, archived: r.get(3)?, color: color(r, 4)? }),
            )?,
            activities: self.rows(
                "SELECT remote_id, name, project_id, archived FROM activities WHERE account_id = ?1 ORDER BY name COLLATE NOCASE",
                [&a],
                |r| Ok(Activity { id: r.get(0)?, name: r.get(1)?, project_id: r.get(2)?, archived: r.get(3)? }),
            )?,
            break_types: self.rows(
                "SELECT remote_id, name, planned_minutes, paid FROM break_types WHERE account_id = ?1 ORDER BY name COLLATE NOCASE",
                [&a],
                |r| Ok(BreakType { id: r.get(0)?, name: r.get(1)?, planned_minutes: r.get(2)?, paid: r.get(3)? }),
            )?,
        })
    }

    // ---- entries ----

    /// Inserts or replaces the entry and its sync targets.
    pub fn save_entry(&self, entry: &TimeEntry) -> Result<()> {
        self.tx(|s| {
            let id = entry.id.to_string();
            s.exec(
                "INSERT INTO time_entries (id, kind, start_ms, end_ms, client, project, activity, description, deleted, updated_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT (id) DO UPDATE SET kind = ?2, start_ms = ?3, end_ms = ?4, client = ?5, project = ?6,
                   activity = ?7, description = ?8, deleted = ?9, updated_ms = ?10",
                params![
                    id,
                    to_json(&entry.kind),
                    ms(entry.start),
                    entry.end.map(ms),
                    entry.client,
                    entry.project,
                    entry.activity,
                    entry.description,
                    entry.deleted,
                    ms(entry.updated_at),
                ],
            )?;
            s.exec("DELETE FROM entry_targets WHERE entry_id = ?1", [&id])?;
            for t in &entry.targets {
                s.exec(
                    "INSERT INTO entry_targets (entry_id, account_id, remote_key, remote_refs, sync_mode, client_id, project_id, activity_id, sync_state, sync_error)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![
                        id,
                        t.account_id.to_string(),
                        t.remote.as_ref().map(|r| r.key.clone()),
                        t.remote.as_ref().map(to_json),
                        t.sync_mode.as_str(),
                        t.client_id,
                        t.project_id,
                        t.activity_id,
                        t.state.code(),
                        t.state.error(),
                    ],
                )?;
            }
            Ok(())
        })
    }

    /// Sets one target's sync state, if the entry has that target.
    pub fn set_target_state(
        &self,
        entry: EntryId,
        account: AccountId,
        state: &SyncState,
    ) -> Result<()> {
        self.exec(
            "UPDATE entry_targets SET sync_state = ?3, sync_error = ?4 WHERE entry_id = ?1 AND account_id = ?2",
            params![entry.to_string(), account.to_string(), state.code(), state.error()],
        )?;
        Ok(())
    }

    /// Removes the entry; its targets and queued operations cascade.
    pub fn purge_entry(&self, id: EntryId) -> Result<()> {
        self.exec("DELETE FROM time_entries WHERE id = ?1", [id.to_string()])?;
        Ok(())
    }

    /// Entries matching `sql_where` with their targets (two queries in total).
    fn query_entries(&self, sql_where: &str, params: impl Params) -> Result<Vec<TimeEntry>> {
        let mut entries = self.rows(
            &format!("SELECT {ENTRY_COLS} FROM time_entries WHERE {sql_where}"),
            params,
            entry_row,
        )?;
        if entries.is_empty() {
            return Ok(entries);
        }
        let ids =
            serde_json::to_string(&entries.iter().map(|e| e.id.to_string()).collect::<Vec<_>>())
                .unwrap_or_default();
        let targets = self.rows(
            "SELECT entry_id, account_id, remote_refs, sync_mode, client_id, project_id, activity_id, sync_state, sync_error
             FROM entry_targets WHERE entry_id IN (SELECT value FROM json_each(?1)) ORDER BY account_id",
            [ids],
            target_row,
        )?;
        let mut by_entry: HashMap<EntryId, Vec<SyncTarget>> = HashMap::new();
        for (entry, target) in targets {
            by_entry.entry(entry).or_default().push(target);
        }
        for e in &mut entries {
            e.targets = by_entry.remove(&e.id).unwrap_or_default();
        }
        Ok(entries)
    }

    /// The entry, including a deleted tombstone.
    pub fn entry(&self, id: EntryId) -> Result<Option<TimeEntry>> {
        Ok(self.query_entries("id = ?1", [id.to_string()])?.pop())
    }

    /// The running entry, if any.
    pub fn running_entry(&self) -> Result<Option<TimeEntry>> {
        Ok(self
            .query_entries(
                "end_ms IS NULL AND deleted = 0 ORDER BY start_ms DESC LIMIT 1",
                [],
            )?
            .pop())
    }

    /// Visible entries overlapping `range` (running ones included), newest end first.
    pub fn entries_in(&self, range: DateRange) -> Result<Vec<TimeEntry>> {
        self.query_entries(
            "deleted = 0 AND start_ms < ?2 AND (end_ms IS NULL OR end_ms > ?1)
             ORDER BY COALESCE(end_ms, 9223372036854775807) DESC, start_ms DESC",
            params![ms(range.start), ms(range.end)],
        )
    }

    /// Every entry including tombstones, oldest start first.
    pub fn all_entries(&self) -> Result<Vec<TimeEntry>> {
        self.query_entries("1 = 1 ORDER BY start_ms, id", [])
    }

    /// Entries with a target at `account` in `range` (tombstones included).
    pub fn targeted_entries_in(
        &self,
        account: AccountId,
        range: DateRange,
    ) -> Result<Vec<TimeEntry>> {
        self.query_entries(
            "start_ms < ?3 AND (end_ms IS NULL OR end_ms > ?2)
             AND id IN (SELECT entry_id FROM entry_targets WHERE account_id = ?1)
             ORDER BY start_ms",
            params![account.to_string(), ms(range.start), ms(range.end)],
        )
    }

    /// The entry whose target at `account` has remote key `key`.
    pub fn entry_by_remote(&self, account: AccountId, key: &str) -> Result<Option<TimeEntry>> {
        Ok(self
            .query_entries(
                "id IN (SELECT entry_id FROM entry_targets WHERE account_id = ?1 AND remote_key = ?2)",
                params![account.to_string(), key],
            )?
            .pop())
    }

    /// Rows changed through this store so far; a cheap "anything written?" check.
    pub fn total_changes(&self) -> u64 {
        self.conn.total_changes()
    }

    /// Entries (not deleted) with client `client` (`None`: none) and, when
    /// given, project `project`.
    pub fn count_entries(&self, client: Option<&str>, project: Option<&str>) -> Result<usize> {
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM time_entries
             WHERE deleted = 0 AND client IS ?1 AND (?2 IS NULL OR project = ?2)",
            params![client, project],
            |r| r.get(0),
        )?;
        Ok(usize::try_from(count).unwrap_or(0))
    }

    /// Up to `limit` distinct client, project or activity names, most
    /// recently started first.
    pub fn recent_names(&self, kind: NameKind, limit: usize) -> Result<Vec<String>> {
        let column = match kind {
            NameKind::Client => "client",
            NameKind::Project => "project",
            NameKind::Activity => "activity",
        };
        self.rows(
            &format!(
                "SELECT {column} FROM time_entries WHERE deleted = 0 AND {column} IS NOT NULL
                 GROUP BY {column} ORDER BY MAX(start_ms) DESC LIMIT ?1"
            ),
            [i64::try_from(limit).unwrap_or(i64::MAX)],
            |r| r.get(0),
        )
    }

    /// Up to `limit` distinct client/project/activity combinations (at least
    /// one name set), most recently started first.
    pub fn recent_projects(&self, limit: usize) -> Result<Vec<RecentProject>> {
        self.rows(
            "SELECT client, project, activity FROM time_entries
             WHERE deleted = 0
               AND (client IS NOT NULL OR project IS NOT NULL OR activity IS NOT NULL)
             GROUP BY client, project, activity ORDER BY MAX(start_ms) DESC LIMIT ?1",
            [i64::try_from(limit).unwrap_or(i64::MAX)],
            |r| {
                Ok(RecentProject {
                    client: r.get(0)?,
                    project: r.get(1)?,
                    activity: r.get(2)?,
                })
            },
        )
    }

    /// Finished entries ending at or after `from`, newest end first.
    pub fn history(&self, from: Timestamp) -> Result<Vec<TimeEntry>> {
        self.query_entries(
            "end_ms IS NOT NULL AND end_ms >= ?1 AND deleted = 0 ORDER BY end_ms DESC, start_ms DESC",
            [ms(from)],
        )
    }

    /// The work entry that ended last at or before `t` (what a break
    /// starting at `t` interrupted).
    pub fn last_work_before(&self, t: Timestamp) -> Result<Option<TimeEntry>> {
        Ok(self
            .query_entries(
                "deleted = 0 AND end_ms IS NOT NULL AND end_ms <= ?1 AND kind = ?2
                 ORDER BY end_ms DESC, start_ms DESC LIMIT 1",
                rusqlite::params![ms(t), to_json(&EntryKind::Work)],
            )?
            .pop())
    }

    /// End of the latest finished entry.
    pub fn last_end(&self) -> Result<Option<Timestamp>> {
        let v: Option<i64> = self
            .conn
            .prepare_cached("SELECT MAX(end_ms) FROM time_entries WHERE deleted = 0")?
            .query_row([], |r| r.get(0))?;
        Ok(v.map(from_ms))
    }

    // ---- queue ----

    pub fn enqueue(
        &self,
        entry: EntryId,
        account: AccountId,
        op: Op,
        before: Option<&TimeEntry>,
    ) -> Result<i64> {
        self.exec(
            "INSERT INTO sync_queue (entry_id, account_id, op, payload) VALUES (?1, ?2, ?3, ?4)",
            params![
                entry.to_string(),
                account.to_string(),
                op.as_str(),
                before.map(to_json)
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// All queued operations of `account`, in insertion order.
    pub fn queue(&self, account: AccountId) -> Result<Vec<QueueItem>> {
        self.rows(
            &format!("SELECT {QUEUE_COLS} FROM sync_queue WHERE account_id = ?1 ORDER BY id"),
            [account.to_string()],
            queue_row,
        )
    }

    /// Scheduling fields of every queued operation of `account`, in order.
    pub fn queue_heads(&self, account: AccountId) -> Result<Vec<QueueHead>> {
        self.rows(
            "SELECT id, entry_id, next_attempt_ms, failed, op FROM sync_queue WHERE account_id = ?1 ORDER BY id",
            [account.to_string()],
            |r| Ok(QueueHead { id: r.get(0)?, entry_id: EntryId(uuid_at(r, 1)?), op: op_at(r, 4)?, next_attempt_at: from_ms(r.get(2)?), failed: r.get(3)? }),
        )
    }

    pub fn queue_item(&self, id: i64) -> Result<Option<QueueItem>> {
        Ok(self
            .rows(
                &format!("SELECT {QUEUE_COLS} FROM sync_queue WHERE id = ?1"),
                [id],
                queue_row,
            )?
            .pop())
    }

    /// Number of queued operations of `account`.
    pub fn pending_count(&self, account: AccountId) -> Result<usize> {
        self.count(
            "SELECT COUNT(*) FROM sync_queue WHERE account_id = ?1",
            [account.to_string()],
        )
    }

    /// Entries whose sync to `account` failed (needs the user).
    pub fn failed_entries(&self, account: AccountId) -> Result<usize> {
        self.count(
            "SELECT COUNT(DISTINCT entry_id) FROM sync_queue WHERE account_id = ?1 AND failed = 1",
            [account.to_string()],
        )
    }

    /// Queued operations of `account` still being retried (not failed).
    pub fn waiting_count(&self, account: AccountId) -> Result<usize> {
        self.count(
            "SELECT COUNT(*) FROM sync_queue WHERE account_id = ?1 AND failed = 0",
            [account.to_string()],
        )
    }

    /// Marks `account`'s queue items as being sent (replacing its earlier
    /// marks); a later edit then queues a new operation instead of joining one.
    pub fn set_sending(&self, account: AccountId, ids: &[i64]) {
        self.sending.borrow_mut().insert(account, ids.to_vec());
    }

    /// Queued operations of the entry at `account` that are not being sent.
    pub fn unsent_ops(&self, entry: EntryId, account: AccountId) -> Result<Vec<QueueItem>> {
        let mut ops = self.rows(
            &format!(
                "SELECT {QUEUE_COLS} FROM sync_queue WHERE entry_id = ?1 AND account_id = ?2 ORDER BY id"
            ),
            [entry.to_string(), account.to_string()],
            queue_row,
        )?;
        if let Some(sending) = self.sending.borrow().get(&account) {
            ops.retain(|q| !sending.contains(&q.id));
        }
        Ok(ops)
    }

    /// The current account's record, if any.
    pub fn current_account_record(&self) -> Result<Option<Account>> {
        Ok(self
            .current_account()?
            .map(|id| self.account(id))
            .transpose()?
            .flatten())
    }

    pub fn has_ops(&self, entry: EntryId, account: AccountId) -> Result<bool> {
        Ok(self.count(
            "SELECT EXISTS (SELECT 1 FROM sync_queue WHERE entry_id = ?1 AND account_id = ?2)",
            [entry.to_string(), account.to_string()],
        )? > 0)
    }

    /// Entries with queued operations at `account`.
    pub fn queued_entries(&self, account: AccountId) -> Result<HashSet<EntryId>> {
        Ok(self
            .rows(
                "SELECT DISTINCT entry_id FROM sync_queue WHERE account_id = ?1",
                [account.to_string()],
                |r| uuid_at(r, 0).map(EntryId),
            )?
            .into_iter()
            .collect())
    }

    pub fn remove_queue_item(&self, id: i64) -> Result<()> {
        self.exec("DELETE FROM sync_queue WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Records a retryable failure. `outcome_unknown`: the attempt got no
    /// definite answer; kept until the operation is removed, since a later
    /// answer does not tell whether this attempt was carried out.
    pub fn defer_queue_item(
        &self,
        id: i64,
        attempts: u32,
        next: Timestamp,
        error: &str,
        outcome_unknown: bool,
    ) -> Result<()> {
        self.exec(
            "UPDATE sync_queue SET attempts = ?2, next_attempt_ms = ?3, last_error = ?4, outcome_unknown = outcome_unknown OR ?5 WHERE id = ?1",
            params![id, attempts, ms(next), error, outcome_unknown],
        )?;
        Ok(())
    }

    /// Records a non-retryable failure.
    pub fn fail_queue_item(&self, id: i64, error: &str) -> Result<()> {
        self.exec(
            "UPDATE sync_queue SET failed = 1, last_error = ?2 WHERE id = ?1",
            params![id, error],
        )?;
        Ok(())
    }

    /// Makes the entry's failed or deferred operations due now and its target pending.
    pub fn retry_entry(&self, entry: EntryId, account: AccountId) -> Result<()> {
        self.tx(|s| {
            s.exec(
                "UPDATE sync_queue SET failed = 0, attempts = 0, next_attempt_ms = 0 WHERE entry_id = ?1 AND account_id = ?2",
                [entry.to_string(), account.to_string()],
            )?;
            if s.has_ops(entry, account)? {
                s.set_target_state(entry, account, &SyncState::Pending)?;
            }
            Ok(())
        })
    }

    /// Un-fails the entry's rejected operations (the user changed it); backoff
    /// of operations waiting for the network is kept.
    pub fn resume_entry(&self, entry: EntryId, account: AccountId) -> Result<()> {
        self.exec(
            "UPDATE sync_queue SET failed = 0, attempts = 0, next_attempt_ms = 0 WHERE entry_id = ?1 AND account_id = ?2 AND failed = 1",
            [entry.to_string(), account.to_string()],
        )?;
        Ok(())
    }

    /// Makes every deferred operation of `account` due now (connection recovered).
    pub fn make_due(&self, account: AccountId) -> Result<()> {
        self.exec(
            "UPDATE sync_queue SET next_attempt_ms = 0 WHERE account_id = ?1 AND failed = 0",
            [account.to_string()],
        )?;
        Ok(())
    }

    /// Drops queued operations for one entry at one account.
    pub fn drop_ops(&self, entry: EntryId, account: AccountId) -> Result<()> {
        self.exec(
            "DELETE FROM sync_queue WHERE entry_id = ?1 AND account_id = ?2",
            [entry.to_string(), account.to_string()],
        )?;
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests;
