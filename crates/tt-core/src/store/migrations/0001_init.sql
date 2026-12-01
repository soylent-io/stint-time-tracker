-- Accounts: non-secret fields only; secrets live in the OS keychain.
CREATE TABLE accounts (
    id                TEXT PRIMARY KEY,
    kind              TEXT NOT NULL,
    display_name      TEXT NOT NULL,
    identity          TEXT NOT NULL,          -- JSON Identity
    default_sync_mode TEXT NOT NULL,
    needs_attention   TEXT,
    is_current        INTEGER NOT NULL DEFAULT 0,
    created_ms        INTEGER NOT NULL
);

-- Catalog cache per account; account_id 00000000-… is the local-only catalog.
CREATE TABLE clients (
    account_id TEXT NOT NULL,
    remote_id  TEXT NOT NULL,
    name       TEXT NOT NULL,
    archived   INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, remote_id)
);

CREATE TABLE projects (
    account_id TEXT NOT NULL,
    remote_id  TEXT NOT NULL,
    name       TEXT NOT NULL,
    client_id  TEXT,
    archived   INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, remote_id)
);

CREATE TABLE activities (
    account_id TEXT NOT NULL,
    remote_id  TEXT NOT NULL,
    name       TEXT NOT NULL,
    project_id TEXT,
    archived   INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, remote_id)
);

CREATE TABLE break_types (
    account_id      TEXT NOT NULL,
    remote_id       TEXT NOT NULL,
    name            TEXT NOT NULL,
    planned_minutes INTEGER,
    paid            INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, remote_id)
);

-- Entries belong to no account; client/project/activity are names.
CREATE TABLE time_entries (
    id          TEXT PRIMARY KEY,
    kind        TEXT NOT NULL,                -- JSON EntryKind
    start_ms    INTEGER NOT NULL,
    end_ms      INTEGER,                      -- NULL = running
    client      TEXT,
    project     TEXT,
    activity    TEXT,
    description TEXT NOT NULL DEFAULT '',
    deleted     INTEGER NOT NULL DEFAULT 0,
    updated_ms  INTEGER NOT NULL
);
CREATE INDEX time_entries_end ON time_entries (end_ms);

-- One row per provider an entry is synced to.
CREATE TABLE entry_targets (
    entry_id    TEXT NOT NULL REFERENCES time_entries (id) ON DELETE CASCADE,
    account_id  TEXT NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    remote_key  TEXT,
    remote_refs TEXT,                         -- JSON RemoteRef
    sync_mode   TEXT NOT NULL,
    client_id   TEXT,
    project_id  TEXT,
    activity_id TEXT,
    sync_state  TEXT NOT NULL,
    sync_error  TEXT,
    PRIMARY KEY (entry_id, account_id)
);
CREATE INDEX entry_targets_remote ON entry_targets (account_id, remote_key);

-- Operations waiting for the provider, processed in id order per entry.
CREATE TABLE sync_queue (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    entry_id        TEXT NOT NULL REFERENCES time_entries (id) ON DELETE CASCADE,
    account_id      TEXT NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    op              TEXT NOT NULL,            -- create/start/stop/update/delete
    payload         TEXT,                     -- JSON before-state
    attempts        INTEGER NOT NULL DEFAULT 0,
    next_attempt_ms INTEGER NOT NULL DEFAULT 0,
    last_error      TEXT,
    failed          INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX sync_queue_account ON sync_queue (account_id, id);
CREATE INDEX sync_queue_entry ON sync_queue (entry_id, account_id);
