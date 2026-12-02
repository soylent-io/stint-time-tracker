//! Numbered SQL migrations, applied in one transaction each at startup.

use rusqlite::{Connection, OptionalExtension};

use super::{Result, StoreError};

/// Migration `n` (1-based) is `MIGRATIONS[n - 1]`.
pub(super) const MIGRATIONS: &[&str] = &[
    include_str!("migrations/0001_init.sql"),
    include_str!("migrations/0002_queue_outcome_unknown.sql"),
    include_str!("migrations/0003_catalog_colors.sql"),
];

/// Schema version this build creates and understands.
#[allow(clippy::cast_possible_truncation)] // a handful of migrations
pub const LATEST_VERSION: u32 = MIGRATIONS.len() as u32;

/// Current schema version; 0 for an empty database.
pub(super) fn version(conn: &Connection) -> Result<u32> {
    let exists: Option<String> = conn
        .query_row(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'schema_version'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    if exists.is_none() {
        return Ok(0);
    }
    let v: Option<u32> = conn
        .query_row("SELECT MAX(version) FROM schema_version", [], |r| r.get(0))
        .optional()?
        .flatten();
    Ok(v.unwrap_or(0))
}

/// Brings the database to [`LATEST_VERSION`]. Refuses, without writing, a
/// database newer than this build.
pub(super) fn migrate(conn: &Connection) -> Result<()> {
    migrate_to(conn, LATEST_VERSION)
}

pub(super) fn migrate_to(conn: &Connection, target: u32) -> Result<()> {
    let current = version(conn)?;
    if current > LATEST_VERSION {
        return Err(StoreError::NewerSchema {
            found: current,
            supported: LATEST_VERSION,
        });
    }
    for v in current + 1..=target {
        let sql = MIGRATIONS[(v - 1) as usize];
        conn.execute_batch("BEGIN IMMEDIATE")?;
        let applied = conn
            .execute_batch("CREATE TABLE IF NOT EXISTS schema_version (version INTEGER NOT NULL)")
            .and_then(|()| conn.execute_batch(sql))
            .and_then(|()| conn.execute("INSERT INTO schema_version (version) VALUES (?1)", [v]))
            .and_then(|_| conn.execute_batch("COMMIT"));
        if let Err(e) = applied {
            let _ = conn.execute_batch("ROLLBACK");
            return Err(e.into());
        }
        tracing::info!(version = v, "database migrated");
    }
    Ok(())
}
