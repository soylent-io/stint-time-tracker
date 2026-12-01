# Tasks

## 1. Crate and client

- [ ] 1.1 Create `crates/tt-provider-clockify` with an HTTP client (`X-Api-Key`, region → base URL table, UTC timestamps); verify with a unit test for each region mapping and header presence via `wiremock`
- [ ] 1.2 Record JSON fixtures for every endpoint in design.md (sanitised) under `tests/fixtures/`; verify fixtures deserialize into the crate's response types
- [ ] 1.3 Implement 429 backoff with `Retry-After`; verify with wiremock tests for one-time and persistent 429

## 2. Trait implementation

- [ ] 2.1 Implement `verify`, `ping()` (`GET /user`) and workspace listing; verify with wiremock tests for 200, 401 and a connect error
- [ ] 2.2 Map Clockify tasks to `Activity` with `project_id` and workspace `forceProjects`/`forceTasks`/`forceDescription` to `Capabilities.required_fields` (both defined in `add-provider-framework`); verify with fixture tests
- [ ] 2.3 Implement `catalog` (paged clients, projects, per-project tasks); verify with wiremock tests including a second page
- [ ] 2.4 Implement `start`, `stop` (with remote-running-id check), `create`, `update`, `delete`; verify with wiremock tests asserting request bodies, including backdated start
- [ ] 2.5 Implement `list` with pagination and running-entry adoption; verify with a 450-entry paged fixture and a running-entry fixture
- [ ] 2.6 Map 400 workspace-rule errors to sync errors with Clockify's message; verify with a wiremock test

## 3. App integration

- [ ] 3.1 Register the provider and add account setup fields (API key, region, workspace picker); verify adding an account against wiremock in an app-level test
- [ ] 3.2 Filter activities by selected project in start and edit forms and hide the sync-mode picker for Clockify; verify with UI state unit tests
- [ ] 3.3 Run the sync-engine contract test suite (shared with Jibble) against the Clockify provider with fixtures; verify all contract tests pass
- [ ] 3.4 Document Clockify setup (where to find the API key, regions) in `docs/providers/clockify.md`; verify the doc covers every setup field
- [ ] 3.5 Manual end-to-end check against a free Clockify workspace (start, stop, edit, delete, web-started timer); record results in the PR; keys from the main clone's `.env` via the `test-support` helper
