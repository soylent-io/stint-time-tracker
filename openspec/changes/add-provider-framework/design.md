# Design

## Context

Stack, threads, domain model and the provider trait sketch are in `openspec/references/architecture.md`. This change makes them concrete. No provider exists yet besides `LocalOnly`; Jibble (change 5) is the first remote one.

## Goals / Non-Goals

**Goals:**
- UI never waits on the network: every command writes the local store first and returns.
- One code path for all providers; provider differences expressed as capability flags.
- Data survives app crashes and offline periods.

**Non-Goals:**
- Several accounts active at once (the model allows it; v1 UI exposes one active account).
- Real-time push from providers (webhooks); pulling is enough.
- Syncing between two providers.

## Decisions

### Local store is the source of truth for the UI
UI reads entries and catalog only from SQLite; the sync engine reconciles in the background. Alternative: call the provider on every view — rejected, it breaks offline use and makes the window slow.

### Schema
Tables: `schema_version`, `accounts`, `clients`, `projects`, `activities` (all with `account_id`, `remote_id`, `archived`), `time_entries` (fields from the domain model plus `remote_refs` JSON, `sync_mode`, `sync_state`, `sync_error`, `dirty`, `deleted`, `updated_at`), `sync_queue` (`id`, `entry_id`, `op` = create/start/stop/update/delete, `payload` JSON of the before-state, `attempts`, `next_attempt_at`, `last_error`). Migrations are numbered SQL files embedded with `include_str!` and applied in a transaction at startup; the app refuses to run against a newer schema version than it knows.

### Queue and retries
One queue worker per account processes operations in insertion order for the same entry (a stop never overtakes its start). Retryable failures (network, 5xx, 429) back off exponentially: 5 s, 10 s, 20 s … capped at 15 min, with jitter. Non-retryable failures (4xx other than 401/408/429) mark the entry `Failed{error}` and stop retrying that entry until the user edits or retries it. 401 triggers one credential refresh (provider-specific) and then counts as non-retryable with an "account needs attention" state.

### Pull and merge
Pull runs for the date range the UI currently shows, after each successful push batch, on manual refresh, and every 5 min while a window is open. Remote entries are matched to local ones by remote id. Rule: **remote wins unless the local entry is dirty** (has queued operations); then the local version is pushed and overwrites the remote. Remote entries not seen locally are inserted; local synced entries missing from a remote pull of the same range are marked deleted.

### Secrets
`keyring` service name `tt.<account-id>`. Account rows store only non-secret fields. Removing an account deletes its keychain item, catalog, entries and queue.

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

### Upload of local-only entries
Offered after an account is added while local-only entries exist, and later from account settings. Matching is by case-insensitive name for client, project and activity against the new account's cached catalog (refreshed first). Preview counts fully matched vs unmatched entries; unmatched can be uploaded without the missing fields, skipped, or the whole upload cancelled. Upload = re-assign entries to the new account and queue `create` for each, oldest first, in the provider's default sync mode; the local copy is replaced only when its `create` succeeds, so a failed upload loses nothing. A running local-only entry is stopped first and included. Alternative: a manual mapping table per unmatched item — deferred; name matching plus the preview covers the common case of recreating the same names.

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
