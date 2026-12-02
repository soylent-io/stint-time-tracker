# Tasks

## 1. Crate and client

- [x] 1.1 Create `crates/tt-provider-clockify` with an HTTP client (`X-Api-Key`, region → base URL table, UTC timestamps); verify with a unit test for each region mapping and header presence via `wiremock`
- [x] 1.2 Write JSON fixtures for every endpoint in design.md under `tests/fixtures/`, from Clockify's API docs (marked "from docs, not recorded live"; re-recorded in L.2); verify fixtures deserialize into the crate's response types
- [x] 1.3 Implement 429 backoff with `Retry-After`; verify with wiremock tests for one-time and persistent 429

## 2. Trait implementation

- [x] 2.1 Implement `verify`, `ping()` (`GET /user`) and workspace listing; verify with wiremock tests for 200, 401 and a connect error
- [x] 2.2 Map Clockify tasks to `Activity` with `project_id` and workspace `forceProjects`/`forceTasks`/`forceDescription` to `Capabilities.required_fields` (both defined in `add-provider-framework`); verify with fixture tests
- [x] 2.3 Implement `catalog` (paged clients, hydrated projects with their tasks, per-project tasks as fallback); verify with wiremock tests including a second page
- [x] 2.4 Implement `start`, `stop` (by entry id, so a timer started elsewhere is never stopped), `create`, `update`, `delete`; verify with wiremock tests asserting request bodies, including backdated start
- [x] 2.5 Implement `list` with pagination and running-entry adoption; verify with a 450-entry paged fixture and a running-entry fixture
- [x] 2.6 Map 400 workspace-rule errors to sync errors with Clockify's message; verify with a wiremock test

## 3. App integration

- [x] 3.1 Register the provider and add account setup (API key field, detected region, workspace via the organization picker); verify adding an account against wiremock through the core worker and the connect flow in app tests
- [x] 3.2 Filter activities by selected project in start and edit forms and hide the sync-mode picker for Clockify; verify with UI state unit tests
- [x] 3.3 Run the sync engine (core worker: verify, save, catalog, start, stop) against the Clockify provider with fixtures (`tests/engine.rs`; Jibble has no fixture-based engine suite to share); verify it passes
- [x] 3.4 Document Clockify setup (where to find the API key, regions) in `docs/providers/clockify.md`; verify the doc covers every setup field
- [x] 3.5 Write the read-only and round-trip contract tests (`tests/contract.rs`, `#[ignore]`d, keys via the `test-support` helper, request counts within the free plan's 30/hour); verify they compile and skip without keys

## L. Live check (needs API key)

Run on 2026-12-02 against a trial workspace (sample data) in the global region; results in `API_NOTES.md`.

- [x] L.1 Check region detection against a real workspace: a key answers 401 on the hosts of other regions, and a regional workspace works only on its prefix host (API_NOTES open question 1)
- [x] L.2 Record fixtures live from a free workspace (sanitised) to replace the doc-based ones; confirm `clientId` on project lists, hydrated `tasks`, `PUT` with `end` stopping a timer, `billable`/`tagIds` handling, max `page-size`, and the 401/400/429 bodies (open questions 2–6, including whether the list holds the running entry); adjust code and API_NOTES
- [x] L.3 Run `cargo test -p tt-provider-clockify --test contract -- --ignored --nocapture --test-threads=1` (read-only and round trip) against the workspace; all pass
- [x] L.4 End-to-end check against a live workspace (start, stop, edit, delete, web-started timer) through the core worker (`tests/engine.rs` `live_end_to_end`, `#[ignore]`d); keys from the main clone's `.env` via the `test-support` helper. Entering the key in the app's dialog was not part of it (the session does not handle the key's value); the dialog flow is covered by the app test
