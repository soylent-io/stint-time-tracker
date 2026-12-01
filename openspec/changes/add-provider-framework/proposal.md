# Proposal

## Why

Every user-facing feature reads and writes time entries that ultimately live in a remote service (Jibble first, Clockify later). Without one provider abstraction, local store and sync engine, each feature would talk to a service API directly, break offline, and make a second provider a rewrite.

## What Changes

- Add the provider trait, capability flags and catalog types to `tt-core` (shape in `openspec/references/architecture.md`).
- Add accounts: add, verify, remove; API secrets stored only in the OS keychain.
- Add the SQLite local store with versioned migrations: accounts, catalog cache, time entries, sync queue.
- Add the sync engine as a core subscription on iced's tokio executor: push queued local changes with retry and backoff, pull remote entries for the visible date range, merge by remote id.
- Add catalog refresh (clients, projects, activities): on start, on demand, and hourly.
- Add a `LocalOnly` provider that keeps entries on this computer, for development, tests and users without an account.
- Add an Accounts section to the settings window.
- Add first-run onboarding: a one-time welcome dialog to connect a provider (guided credential setup, verification, default sync mode) or continue local-only, and a "Sync N entries to <provider>?" question when a provider becomes current.
- Local data is authoritative: entries created in a provider's own apps are imported; remote edits or deletions of known entries are overwritten with local values, except corrections made by someone else (e.g. a manager) or in approved periods, which win.
- Per-provider sync status: entries store client/project/activity by name and have a sync state per provider (the UI shows only the current provider's); Stint syncs only with the current provider (none in local-only mode); other providers are marked outdated / pending delete and catch up when they become current again.
- Add offline detection and a connection status bar at the top of the main window (Online, Syncing, Offline since …, Provider error, Local only) with Retry now.

## Capabilities

### New Capabilities
- `provider-accounts`: first-run onboarding, configuring provider connections, catch-up sync when switching provider, storing their secrets, refreshing their catalog, and exposing provider capabilities to the UI.
- `entry-sync`: keeping the local store and the provider in agreement: offline queue, retries, per-entry sync state, pull and merge, conflict rule, error reporting, connectivity detection and status display.

### Modified Capabilities
<!-- none -->

## Impact

- New modules in `tt-core`: `provider`, `store` (rusqlite + migrations), `sync`, `catalog`, `account`.
- `tt-app`: Accounts settings page; status channel for sync errors.
- Dependencies: `if-watch` (network-change hints), `rusqlite` (bundled), `keyring`, `uuid`, `chrono`, `async-trait` (or native async traits), `wiremock` (dev).
- All later changes (5–15 in `openspec/references/execution-plan.md`) build on this.
