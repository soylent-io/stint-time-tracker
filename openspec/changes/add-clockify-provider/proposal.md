# Proposal

## Why

The app is meant to support more than Jibble. Adding Clockify, a widely used tracker with a clean REST API, gives users a second backend and proves the provider abstraction holds without changes to UI or core flows.

## What Changes

- New provider `clockify` implementing the provider trait from `add-provider-framework` (see `openspec/references/architecture.md` — Provider trait).
- Account setup: API key (stored in the OS keychain), workspace selection, region setting for non-default data regions.
- Catalog: clients, projects (with client), tasks mapped to activities.
- Running timer maps to a Clockify entry with no end; stop sets the end. Completed entries can be created, updated and deleted. Backdated start is supported.
- History sync: list the user's entries for a date range with pagination.
- Backoff on HTTP 429 rate limiting.

## Capabilities

### New Capabilities
- `clockify-provider`: Connecting a Clockify account and syncing clients, projects, tasks and time entries with it.

### Modified Capabilities

## Impact

- New crate `crates/tt-provider-clockify` (depends only on `tt-core`).
- `tt-app`: provider registry entry and account setup form fields (API key, workspace, region).
- Possible `tt-core` trait change: project-scoped activities (see design.md — Findings).
- Tests use recorded HTTP fixtures with `wiremock`; no live Clockify calls in CI.
