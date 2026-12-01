# Tasks

## 1. Domain model and provider trait

- [ ] 1.1 Add `Account`, `Client`, `Project`, `Activity`, `TimeEntry`, `SyncMode`, `SyncState`, `RemoteRef` types to `tt-core::model` (`Activity.project_id: Option<ProjectId>`, `TimeEntry.kind` = `Work | Break`, `BreakType`, `Capabilities.required_fields`, `reopen`, `breaks`); verify with unit tests for (de)serialization and the "one running entry per account" invariant
- [ ] 1.2 Add the `Provider` trait (including `ping()` and `edit_impact()` with default implementations), `Capabilities` and `ProviderError` (retryable / non-retryable / auth) to `tt-core::provider`; verify it compiles with a test double implementing it
- [ ] 1.3 Document the trait contract (ordering, idempotency, error classes) in rustdoc; verify `cargo doc -p tt-core` builds without warnings

## 2. Local store

- [ ] 2.1 Add `rusqlite` (bundled) and migration runner with embedded `0001_init.sql` (tables per design.md); verify a test opens a fresh DB and reaches the latest version
- [ ] 2.2 Refuse to open a DB with a newer schema version; verify with a test that writes a higher version and expects an error and an unchanged file
- [ ] 2.3 Implement repositories for accounts, catalog, entries and queue; verify CRUD unit tests against an in-memory DB
- [ ] 2.4 Add a migration test harness that applies all migrations from every earlier version; verify it runs in `cargo test`

## 3. Accounts and secrets

- [ ] 3.1 Implement keychain storage via `keyring` (service `tt.<account-id>`); verify with a test using the keyring mock backend and a scan asserting no secret in config/data files
- [ ] 3.2 Implement add (verify then save), switch active, remove (with pending-change count); verify unit tests for each scenario in `provider-accounts` spec
- [ ] 3.3 Report a named error when the credential store is unavailable; verify with a mock backend returning `NoStorageAccess`

## 4. LocalOnly provider

- [ ] 4.1 Implement `LocalOnly` with locally managed catalog; verify start/stop/create/update/delete/list unit tests pass with no network
- [ ] 4.2 Make `LocalOnly` the default when no account exists; verify by launching with an empty data dir and starting an entry; unit-test default-provider selection with an empty store

## 5. Sync engine

- [ ] 5.1 Implement the per-account queue worker on the tokio runtime with ordered processing per entry; verify a test that queues start+stop offline and asserts call order on a mock provider
- [ ] 5.2 Implement backoff (5 s doubling, 15 min cap, jitter) and retryable/non-retryable/auth classification; verify with paused-time tokio tests
- [ ] 5.3 Implement pull + merge by remote id with the conflict rule; verify tests for remote-only insert, remote delete, remote-wins, local-dirty-wins
- [ ] 5.4 Emit state snapshots and errors as `Message::State` from the core subscription; verify with an integration test that drives `update` from the subscription stream
- [ ] 5.5 Add `Connectivity` state, outcome classification (network vs HTTP), debounce, and `Provider::ping()` with default `verify()`; verify with mock-provider tests for each scenario in the connection requirements of `specs/entry-sync/spec.md` using paused tokio time
- [ ] 5.6 Schedule connectivity checks (confirm after failure, every 30 s while Offline, window open with stale `last_ok`, wake/unlock, `if-watch` network change, Retry now) and wake the queue worker on recovery; verify with paused-time tests that pending changes are pushed within 30 s of recovery and no checks run while Online and idle
- [ ] 5.7 Log every provider error with `tracing` (secrets redacted); verify a test asserting the log line exists and contains no secret

## 6. Catalog refresh

- [ ] 6.1 Refresh catalog at startup, hourly and on demand; filter archived items from selectors; verify with paused-time tests and a mock provider
- [ ] 6.2 Keep the cached catalog when refresh fails offline; verify with a mock returning a network error

## 7. Settings UI

- [ ] 7.1 Add the Accounts page in iced (list, add with provider picker, verify, set active, remove with confirmation, "needs attention" badge, refresh catalog button); verify manually on macOS, Windows and Linux and with an `iced_test` test of the add flow; plus `update()` unit tests for set-active, remove confirmation and the needs-attention badge
- [ ] 7.2 Add the connection status bar at the top of the main window (icon + text for each state, "Checking…", click for Retry now / open account settings on auth error); verify `iced_test` tests render each state's text and that clicking emits a retry command
- [ ] 7.3 Add `Provider::setup_info()` and `SetupInfo` (steps, credentials URL, fields) with a `LocalOnly` and a test-double implementation; verify unit tests that the dialog model is built from it without network
- [ ] 7.4 Document account setup and the local-only mode in `docs/accounts.md`; verify the doc lists each step shown in the UI and explains the connection states

## 8. Onboarding and local upload

- [ ] 8.1 Add `onboarding_done` setting and the decision function (first launch × accounts exist → show); verify unit tests for first launch, after skip, after choice, and with an existing account
- [ ] 8.2 Build the welcome dialog (provider choices, continue without account, guided steps + link + fields, verification result, default sync mode and warnings, finish opens start form) on the shared add-account flow; verify `update()` tests for every transition and `iced_test` tests for the first-launch and connect scenarios in `specs/provider-accounts/spec.md`
- [ ] 8.3 Implement name matching (case-insensitive) of local clients/projects/activities to the account catalog and the matched/unmatched preview; verify table-driven unit tests including partial matches and duplicate names
- [ ] 8.4 Implement the upload (reassign, queue `create` oldest first, replace local copy only on success, stop and include a running local entry, skip/without-fields/cancel); verify in-memory provider tests for all-match, skip-unmatched, failure mid-upload and keep-local
- [ ] 8.5 Document onboarding and local upload in `docs/accounts.md`; verify the doc matches the dialog steps
