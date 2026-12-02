# Tasks

Sections 1–4 were done against the Toggl Track API v9; section 5 switches the provider to the Toggl 2.0 API (maintainer decision 2026-12-02), reusing the request budget, error mapping and app integration.

## 1. Fixtures

- [x] 1.1 Write wiremock fixtures for every call in design.md based on Toggl's official API v9 docs, marked "from docs, not recorded live" in `crates/tt-provider-toggl/tests/fixtures/README`; record each assumption in `crates/tt-provider-toggl/API_NOTES.md`; verify the notes list every call
- [x] 1.2 Add `TOGGL_API_TOKEN` (and optional `TOGGL_WORKSPACE_ID`) to `dot.env` and the test `.env` helper; verify `#[ignore]` contract tests skip with a message when missing

## 2. Client and account

- [x] 2.1 Create `tt-provider-toggl` with the HTTP client (Basic auth with token, request budget/token bucket, 402/429 handling); verify unit tests for the budget and backoff with a fake clock
- [x] 2.2 Implement `verify`, workspace choice, `ping` and `setup_info` (where to find the API token); verify wiremock tests for one and several workspaces and a rejected token

## 3. Catalog and time

- [x] 3.1 Implement `catalog` (clients, active projects, tasks only when available) and `capabilities`; verify fixture tests for workspaces with and without tasks
- [x] 3.2 Implement start (`duration: -1`, `created_with`), stop, create, update, delete, list and current-entry import; verify wiremock tests asserting request bodies

## 4. Integration

- [x] 4.1 Register Toggl in onboarding and account settings (token, workspace picker, "syncing delayed" status); verify `iced_test` tests for the setup flow
- [x] 4.2 Document Toggl setup (API token location, free-plan limits: 5 users, ~30 requests/hour) in `docs/providers/toggl.md`; verify the doc covers every setup field

## 5. Switch to the Toggl 2.0 API

- [x] 5.1 Record fixtures live from the Toggl 2.0 API (read calls, personal data removed) and rewrite `API_NOTES.md` for the calls in design.md; verify the notes list every call and mark what is confirmed live
- [x] 5.2 Switch the client to `https://focus.toggl.com/api/` with Bearer API keys (401 → needs attention), one budget per key, and Toggl 2.0 error bodies; verify unit tests for auth, quota and error mapping
- [x] 5.3 Rework `verify` (workspaces, current workspace first, `org:ws` choice), `ping`, `setup_info` (API key, no expiry) and `catalog` (paged clients, projects, project tasks as activities); verify wiremock tests with recorded fixtures
- [x] 5.4 Rework start (`tracking/start`), stop and update (`PATCH` by id), create (taskless or per task), delete, list (paged, own entries) and current-entry import (200/204); verify wiremock tests asserting request bodies
- [x] 5.5 Update `docs/providers/toggl.md`, README and the app's Toggl setup test for Toggl 2.0; verify the doc covers every setup field

## 6. Live check (needs API key)

- [x] 6.1 With a Toggl 2.0 API key and test workspace in the main clone's `.env`, run the `#[ignore]` contract test including the write round trip (start, stop, update, list, delete); verify results in `API_NOTES.md`
