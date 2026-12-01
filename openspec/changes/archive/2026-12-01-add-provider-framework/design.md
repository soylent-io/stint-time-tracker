# Design

## Context

Stack, threads, domain model and the provider trait sketch are in `openspec/references/architecture.md`. This change makes them concrete. No provider exists yet besides `LocalOnly`; Jibble (change 5) is the first remote one.

## Goals / Non-Goals

**Goals:**
- UI never waits on the network: every command writes the local store first and returns.
- One code path for all providers; provider differences expressed as capability flags.
- Data survives app crashes and offline periods.

**Non-Goals:**
- Several accounts active at once (the model allows it; v1 UI exposes one current account).
- Real-time push from providers (webhooks); pulling is enough.
- Syncing between two providers.

## Decisions

### Local store is the source of truth for the UI
UI reads entries and catalog only from SQLite; the sync engine reconciles in the background. Alternative: call the provider on every view — rejected, it breaks offline use and makes the window slow.

### Schema
Tables: `schema_version`, `accounts`, `clients`, `projects`, `activities` (all with `account_id`, `remote_id`, `archived`), `time_entries` (fields from the domain model: client, project and activity **names**, `deleted`, `updated_at`; a pending change is a queue row, so no `dirty` flag), `entry_targets` (`entry_id`, `account_id`, `remote_refs` JSON, `sync_mode`, client/project/activity ids in that account's catalog, `sync_state`, `sync_error`), `sync_queue` (`id`, `entry_id`, `account_id`, `op` = create/start/stop/update/delete, `payload` JSON of the before-state, `attempts`, `next_attempt_at`, `last_error`). Migrations are numbered SQL files embedded with `include_str!` and applied in a transaction at startup; the app refuses to run against a newer schema version than it knows.

### Per-provider targets
An entry stores client, project and activity by **name**; it belongs to no account. Each provider it is synced to has one `entry_targets` row with that provider's remote refs, sync mode, catalog ids (matched by name, case-insensitive) and sync state. Stint syncs only with the current provider (none in local-only mode): create/start/stop/edit/delete queue operations for its target, and every other target becomes `Outdated` (edit) or `PendingDelete` (delete; the entry is hidden but kept as a tombstone until no target remains). When a provider becomes current (login, add, switch), Stint asks once: "Sync N entries to <provider>?" where N counts entries it does not have yet, outdated ones and pending deletes; confirming queues `create`/`update`/`delete`. The local store is authoritative for every entry. Alternatives: an owning ("home") account per entry — rejected, names plus per-provider ids are enough and avoid ownership rules; pushing to all providers at once — rejected, one live provider and no prompts on edit; multi-master merge — rejected, no common change history.

### Queue and retries
One queue worker per account processes operations in insertion order for the same entry (a stop never overtakes its start). Retryable failures (network, 5xx, 429) back off exponentially: 5 s, 10 s, 20 s … capped at 15 min, with jitter. Non-retryable failures (4xx other than 401/408/429) mark the entry `Failed{error}` and stop retrying that entry until the user edits or retries it. 401 triggers one credential refresh (provider-specific) and then counts as non-retryable with an "account needs attention" state.

### Pull and merge
Pull runs for the date range the UI currently shows, after each successful push batch, on manual refresh, and every 5 min while a window is open. Only the current account is pulled. Remote entries are matched to local targets by remote id. **Local data is authoritative:** remote entries unknown locally are imported (a new entry with a target for that account); for known entries any remote difference or deletion queues an `update` or `create` that restores the local version — remote values are never merged back — **except** when `Provider::is_foreign_change(&remote)` says the change was made by someone else (e.g. a manager) or falls in an approved/locked period: then the remote version replaces local data (or deletes it), pending local operations for that entry and account are dropped, and other targets become `Outdated`/`PendingDelete`. Default implementation: `false`. Alternative: remote wins unless local is dirty — rejected per product decision: local store is the single source of truth for the user's own changes.

### Secrets
`keyring` service name `tt.<account-id>`. Implemented with `keyring-core` plus the per-OS store crates (`apple-native-keyring-store`, `windows-native-keyring-store`, `zbus-secret-service-keyring-store` with the async-io runtime), as keyring 4 recommends for applications; `tt-platform::keychain` picks the store, core only sees `keyring-core`, and tests use its mock store. One item per account (user `credentials`) holds the JSON credential fields. Account rows store only non-secret fields. Removing an account deletes its keychain item, catalog, entries and queue.

### Capabilities
`Capabilities { backdated_start, running_timer, edit, delete, clients, activities, sync_modes: Vec<SyncMode>, required_fields, reopen, breaks, max_description_len }`. `reopen` says whether an ended entry can be made running again via `update` (used by idle "keep idle time"). `breaks` lists break types the provider supports (empty if none; see `add-breaks`). `required_fields` lists fields the backend forces (project, activity, description) so forms validate before sending. `Activity` carries an optional `project_id`: workspace-wide activities (Jibble) have none, project-scoped ones (Clockify tasks) are filtered by the selected project. The UI hides or disables controls from these flags; core also enforces them and rejects unsupported commands.

### Connection status
Per-account `Connectivity` state in the sync engine: `Online { last_ok }`, `Syncing { pending }`, `Offline { since, pending }`, `ProviderError { kind: Auth | Service, message }`, `Checking`, `LocalOnly`. It is part of every `AppState` snapshot; the main window renders it in a one-line bar at the top.

- **Source of truth is real requests.** Every provider call reports its outcome: a network-level error (DNS, connect, TLS, timeout) counts as a failure; *any* HTTP response proves the host is reachable (401 → `ProviderError::Auth`, 5xx → `ProviderError::Service`). Alternative: trust OS reachability APIs — rejected as the authority, because a VPN, captive portal or a blocked API host makes them say "online" while the provider is unreachable.
- **Connectivity check.** `Provider::ping()` with a default implementation calling `verify()`; providers override it with their cheapest authenticated GET (Jibble: `LatestTimeEntry`; Clockify: `GET /user`). Runs: after a first network failure (to confirm), every 30 s while Offline, on window open when `last_ok` is older than 60 s, on wake/unlock, on OS network-change hints, and on "Retry now". No checks while Online with nothing pending; regular pulls (every 5 min while the window is open) keep `last_ok` fresh.
- **Debounce.** Offline only after two consecutive network failures or a failure plus a failed check, to avoid flicker on one dropped request. Back to Online on the first success, which also wakes the queue worker so pending changes are pushed without waiting for backoff.
- **OS network-change hints.** `if-watch` (interface address changes on macOS, Windows, Linux) triggers an immediate check. Hints never set the state themselves.

### Onboarding
Shown when `settings.onboarding_done` is false and no account exists; any exit (choice or close) sets it. Each provider supplies `Provider::setup_info() -> SetupInfo { display_name, steps: Vec<String>, credentials_url, fields: Vec<CredentialField> }` (static, no network), so the dialog is generic: choice → steps + link + fields → `verify()` → identity, provider options (e.g. default sync mode) and warnings → done. The same flow backs "Add account" in settings, so there is one code path. The dialog is an iced window opened from `boot` when needed; nothing is saved until verification succeeds.

### Catch-up sync
Offered when a provider becomes current and it has entries to create, update or delete; also available later from account settings. One question: "Sync N entries to <provider>?" with Sync / Not now and a Details view. Details lists counts (new, updated, deleted) and the new entries whose client/project/activity names have no match in that provider's catalog (refreshed first); those sync without the unmatched fields unless the user unticks "include entries with unmatched names". Confirm = add a target per new entry and queue `create` oldest first in `Provider::backfill_sync_mode()` (default: the account default; Jibble: hour entry), plus `update`/`delete` for outdated and pending-delete targets. Not now changes nothing; the question returns on the next switch or from settings. Alternative: a manual mapping table per unmatched name — deferred.

### Edit impact
`Provider::edit_impact(before, after, neighbours) -> Vec<EntryChange>` is a pure function (no network) telling core which other local entries an edit will also change. Default: none. Jibble clock in/out returns neighbours that share a punch or get split. Core applies those changes locally in the same transaction and the editor previews them.

### LocalOnly provider
Implements the trait with no network: every operation succeeds immediately, catalog is user-managed (add client/project/activity locally). Used by unit tests, UI development and users who track without an account.

## Risks / Trade-offs

- [Status says Online while the provider is down for writes only] → write failures still mark entries failed or pending; the bar shows Syncing with the pending count.
- [30 s checks while offline cost wakeups] → only while Offline and only one small request; stop once Online.

- [Remote-wins can drop an edit made in the web app while a local edit is queued] → documented conflict rule; local edit shown as pending so the user knows which version will win.
- [Linux without a Secret Service daemon (minimal WMs)] → account add fails with a clear message naming the missing service; no plain-text fallback.
- [Pulling large ranges is slow on some APIs] → pull only the visible range; page older history on demand (change 7).
- [Schema mistakes are hard to undo after release] → migrations tested from every previous version in CI.

## Migration Plan

First release; migration `0001_init.sql` creates the schema. Later changes add numbered migrations.
