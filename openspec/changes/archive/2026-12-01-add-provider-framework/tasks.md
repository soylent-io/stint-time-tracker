# Tasks

## 1. Domain model and provider trait

- [x] 1.1 Add `Account`, `Client`, `Project`, `Activity`, `TimeEntry`, `SyncMode`, `SyncState`, `RemoteRef` types to `tt-core::model` (`Activity.project_id: Option<ProjectId>`, `TimeEntry.kind` = `Work | Break`, client/project/activity stored by name, `SyncTarget` per account, `BreakType`, `Capabilities.required_fields`, `reopen`, `breaks`); verify with unit tests for (de)serialization and the "one running entry per account" invariant
- [x] 1.2 Add the `Provider` trait (including `ping()` and `edit_impact()` with default implementations), `Capabilities` and `ProviderError` (retryable / non-retryable / auth) to `tt-core::provider`; verify it compiles with a test double implementing it
- [x] 1.3 Document the trait contract (ordering, idempotency, error classes) in rustdoc; verify `cargo doc -p tt-core` builds without warnings

## 2. Local store

- [x] 2.1 Add `rusqlite` (bundled) and migration runner with embedded `0001_init.sql` (tables per design.md, including `entry_targets`); verify a test opens a fresh DB and reaches the latest version
- [x] 2.2 Refuse to open a DB with a newer schema version; verify with a test that writes a higher version and expects an error and an unchanged file
- [x] 2.3 Implement repositories for accounts, catalog, entries and queue; verify CRUD unit tests against an in-memory DB
- [x] 2.4 Add a migration test harness that applies all migrations from every earlier version; verify it runs in `cargo test`

## 3. Accounts and secrets

- [x] 3.1 Implement keychain storage via `keyring` (service `tt.<account-id>`); verify with a test using the keyring mock backend and a scan asserting no secret in config/data files
  - Open: build and run the Windows and Linux keychain stores (only macOS compiled here; CI from change 2 covers the build).
- [x] 3.2 Implement add (verify then save), switch active, remove (with pending-change count); verify unit tests for each scenario in `provider-accounts` spec
- [x] 3.3 Report a named error when the credential store is unavailable; verify with a mock backend returning `NoStorageAccess`

## 4. LocalOnly provider

- [x] 4.1 Implement `LocalOnly` with locally managed catalog; verify start/stop/create/update/delete/list unit tests pass with no network
- [x] 4.2 Make `LocalOnly` the default when no account exists; verify by launching with an empty data dir and starting an entry; unit-test default-provider selection with an empty store
  - Open: start an entry from the UI once change 6 adds the start form (launch with an empty profile checked on macOS; core path covered by `local_only_by_default_without_network`).

## 5. Sync engine

- [x] 5.1 Implement the per-account queue worker on the tokio runtime with ordered processing per entry; verify a test that queues start+stop offline and asserts call order on a mock provider
- [x] 5.2 Implement backoff (5 s doubling, 15 min cap, jitter) and retryable/non-retryable/auth classification; verify with paused-time tokio tests
- [x] 5.3 Implement pull for the current account: import unknown remote entries, and for known entries queue `update`/`create` restoring local values on any remote difference or deletion; add `Provider::is_foreign_change()` (default `false`) and apply foreign edits/deletes locally, dropping queued operations for that entry; verify tests for remote-only import, own remote edit restored, own remote delete re-created, foreign edit taken, foreign delete taken, and no change when equal
- [x] 5.4a Sync edits and deletes to the current account only and mark other targets `Outdated`/`PendingDelete` (tombstone until all targets gone), without prompts; verify in-memory tests with two accounts for edit, delete and switching back
- [x] 5.4 Emit state snapshots and errors as `Message::State` from the core subscription; verify with an integration test that drives `update` from the subscription stream
- [x] 5.5 Add `Connectivity` state, outcome classification (network vs HTTP), debounce, and `Provider::ping()` with default `verify()`; verify with mock-provider tests for each scenario in the connection requirements of `specs/entry-sync/spec.md` using paused tokio time
- [x] 5.6 Schedule connectivity checks (confirm after failure, every 30 s while Offline, window open with stale `last_ok`, wake/unlock, `if-watch` network change, Retry now) and wake the queue worker on recovery; verify with paused-time tests that pending changes are pushed within 30 s of recovery and no checks run while Online and idle
  - Open: no OS wake/unlock source sends `Command::SystemWoke` yet; change 11 (idle detection) adds sleep/lock events and must wire them. Until then the 30 s offline checks and network-change hints cover recovery.
- [x] 5.7 Log every provider error with `tracing` (secrets redacted); verify a test asserting the log line exists and contains no secret

## 6. Catalog refresh

- [x] 6.1 Refresh catalog at startup, hourly and on demand; filter archived items from selectors; verify with paused-time tests and a mock provider
- [x] 6.2 Keep the cached catalog when refresh fails offline; verify with a mock returning a network error

## 7. Settings UI

- [x] 7.1 Add the Accounts page in iced (list, add with provider picker, verify, set active, remove with confirmation, "needs attention" badge, refresh catalog button); verify manually on macOS, Windows and Linux and with an `iced_test` test of the add flow; plus `update()` unit tests for set-active, remove confirmation and the needs-attention badge
  - Open: manual check of the Accounts page on Windows and Linux; on macOS checked without a remote provider (Jibble arrives in change 5).
- [x] 7.2 Add the connection status bar at the top of the main window (icon + text for each state, "Checking…", click for Retry now / open account settings on auth error); verify `iced_test` tests render each state's text and that clicking emits a retry command
- [x] 7.3 Add `Provider::setup_info()` and `SetupInfo` (steps, credentials URL, fields) with a `LocalOnly` and a test-double implementation; verify unit tests that the dialog model is built from it without network
- [x] 7.4 Document account setup and the local-only mode in `docs/accounts.md`; verify the doc lists each step shown in the UI and explains the connection states

## 8. Onboarding and syncing to other providers

- [x] 8.1 Add `onboarding_done` setting and the decision function (first launch × accounts exist → show); verify unit tests for first launch, after skip, after choice, and with an existing account
- [x] 8.2 Build the welcome dialog (provider choices, continue without account, guided steps + link + fields, verification result, default sync mode and warnings, finish opens start form) on the shared add-account flow; verify `update()` tests for every transition and `iced_test` tests for the first-launch and connect scenarios in `specs/provider-accounts/spec.md`
- [x] 8.3 Implement name matching (case-insensitive) of new entries' clients/projects/activities to the target catalog; verify table-driven unit tests including partial matches and duplicate names
- [x] 8.4 Implement the catch-up question ("Sync N entries to <provider>?" on login/add/switch; N = missing + outdated + pending delete; Details with counts and unmatched names; queue `create`/`update`/`delete`; Not now; no question when nothing to sync); verify in-memory provider tests for every scenario in the catch-up requirement
- [x] 8.4a Block switching the current account while an entry runs (ask to stop first); verify `update()` tests
- [x] 8.5 Document onboarding, per-provider sync and catch-up sync in `docs/accounts.md`; verify the doc matches the dialogs
