# Proposal

## Why

Jibble's API likely needs a paid plan, and Clockify and Toggl now cap their free plans at 5 users. Kimai is open source and free to self-host with unlimited users and a complete REST API, so teams that run their own server can use Stint without a paid tracker.

## What Changes

- New `tt-provider-kimai` crate implementing the provider trait (see `openspec/references/architecture.md`).
- Account setup: Kimai server URL plus a personal API token (Bearer) created in the Kimai user profile; secret stored in the OS keychain.
- Catalog: customers → clients, projects (per customer), activities (global or project-specific).
- Running timers, start/stop, completed entries, edit and delete map to Kimai timesheets; timers started in Kimai's web UI are imported.
- Time conversion: Kimai expects local date-times without offset in the user's Kimai time zone; Stint converts from and to UTC using that time zone.
- Required fields: Kimai timesheets need a project and an activity; the provider reports them via `Capabilities.required_fields`.
- Live checks run against a local Kimai in Docker, so no paid account is needed.

## Capabilities

### New Capabilities
- `kimai-provider`: connecting a self-hosted or cloud Kimai account and syncing catalog and time entries.

### Modified Capabilities

## Impact

- New crate `crates/tt-provider-kimai`; registered in onboarding and account setup (`Provider::setup_info`).
- Depends on change 8 (`add-time-entry-editing`); builds only on the provider trait from change 4.
- API reference: https://www.kimai.org/documentation/rest-api.html (each instance also serves its own API docs at `/api/doc`).
