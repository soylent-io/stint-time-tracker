# Tasks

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

## 5. Live check (needs API key)

- [ ] 5.1 With a Toggl account (free is enough) in the main clone's `.env`, confirm every call in design.md, re-record fixtures live, and run the `#[ignore]` contract tests; verify results in `API_NOTES.md`
