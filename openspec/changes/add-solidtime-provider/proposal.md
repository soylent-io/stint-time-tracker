# Proposal

## Why

solidtime is an open-source time tracker that is free to self-host with unlimited users and offers a public REST API with personal access tokens. Supporting it gives teams a second free, self-hostable backend next to Kimai, with a data model (clients, projects, tasks, time entries with start and end) close to Stint's.

## What Changes

- New `tt-provider-solidtime` crate implementing the provider trait (see `openspec/references/architecture.md`).
- Account setup: solidtime server URL (cloud or self-hosted) plus a personal API token (Bearer) from the profile settings; the user picks the organization when they belong to several. Token stored in the OS keychain.
- Catalog: clients, projects (with client), tasks as activities (per project).
- Running timers, start/stop, completed entries, edit and delete map to solidtime time entries; a timer started in solidtime's web app is imported.
- Live checks run against a local solidtime in Docker, so no paid account is needed.

## Capabilities

### New Capabilities
- `solidtime-provider`: connecting a solidtime account and organization and syncing catalog and time entries.

### Modified Capabilities

## Impact

- New crate `crates/tt-provider-solidtime`; registered in onboarding and account setup (`Provider::setup_info`).
- Depends on change 8; builds only on the provider trait from change 4. Independent of the Kimai change.
- API reference: https://docs.solidtime.io (API access guide and API reference).
