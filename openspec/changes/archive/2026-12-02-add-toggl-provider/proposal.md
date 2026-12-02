# Proposal

## Why

Toggl is a widely used time tracker whose public API is available on every plan, including Free. Toggl's current product, Toggl 2.0 (focus.toggl.com, the successor of Toggl Track), has its own API and API keys: a Toggl 2.0 key does not work on the Toggl Track API v9 (confirmed live 2026-12-02), and new accounts get Toggl 2.0. Supporting it lets small teams and individuals use Stint with an account they may already have.

## What Changes

- New `tt-provider-toggl` crate implementing the provider trait (see `openspec/references/architecture.md`) against the Toggl 2.0 API.
- Account setup: personal API key from the Toggl 2.0 profile; workspace choice when the user belongs to several. Key stored in the OS keychain.
- Catalog: clients, projects (with client); tasks of a project as activities.
- Running timers, start/stop, completed entries, edit and delete map to Toggl time entries; a timer started in Toggl's apps is imported.
- Low request volume: the Free plan allows 30 API requests per hour; the provider batches and caches to stay within it.
- Not supported: the Toggl Track API v9. Track users can live-sync Track with Toggl 2.0 (Toggl feature) and connect Stint to Toggl 2.0.

## Capabilities

### New Capabilities
- `toggl-provider`: connecting a Toggl 2.0 account and workspace and syncing catalog and time entries.

### Modified Capabilities

## Impact

- New crate `crates/tt-provider-toggl`; registered in onboarding and account setup (`Provider::setup_info`).
- Depends on the provider framework (change 4) only.
- API reference: https://engineering.toggl.com/docs/focus/ (Toggl 2.0 API, Swagger file `focus.json`).
