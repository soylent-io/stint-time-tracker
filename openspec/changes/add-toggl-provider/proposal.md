# Proposal

## Why

Toggl Track is a widely used time tracker whose public API is available on every plan, including Free (up to 5 users). Supporting it lets small teams and individuals use Stint with an account they may already have.

## What Changes

- New `tt-provider-toggl` crate implementing the provider trait (see `openspec/references/architecture.md`).
- Account setup: personal API token from the Toggl profile; workspace choice when the user belongs to several. Token stored in the OS keychain.
- Catalog: clients, projects (with client); tasks as activities where the workspace plan offers tasks.
- Running timers, start/stop, completed entries, edit and delete map to Toggl time entries; a timer started in Toggl's apps is imported.
- Low request volume: the Free plan allows about 30 API requests per hour; the provider batches and caches to stay within it.

## Capabilities

### New Capabilities
- `toggl-provider`: connecting a Toggl Track account and workspace and syncing catalog and time entries.

### Modified Capabilities

## Impact

- New crate `crates/tt-provider-toggl`; registered in onboarding and account setup (`Provider::setup_info`).
- Depends on the provider framework (change 4) only.
- API reference: https://engineering.toggl.com/docs/ (Track API v9).
