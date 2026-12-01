# Tasks

## 1. Local Kimai and spike

- [ ] 1.1 Add `dev/kimai/docker-compose.yml` running the official Kimai image with a seeded test user, customer, project, global and project-specific activities; against it confirm every call in design.md (stop path, active endpoint, date-time format, time-zone behavior, multiple active timesheets) and record findings in `crates/tt-provider-kimai/API_NOTES.md`; verify `docker compose up` gives a working instance and the notes cover each call
- [ ] 1.2 Record wiremock fixtures from the local instance under `crates/tt-provider-kimai/tests/fixtures/`; verify they contain no real tokens
- [ ] 1.3 Add `KIMAI_URL` and `KIMAI_API_TOKEN` to `dot.env` and the test `.env` helper; verify `#[ignore]` contract tests skip with a message when they are missing

## 2. Client and account

- [ ] 2.1 Create `tt-provider-kimai` with the HTTP client (base URL normalization, Bearer auth, paging); verify unit tests for URL handling (trailing slash, sub-path, http warning) and headers via wiremock
- [ ] 2.2 Implement `verify`, `ping` and `setup_info` (steps to create an API token in the Kimai profile); verify wiremock tests for success, wrong token, unreachable server

## 3. Catalog and time

- [ ] 3.1 Implement `catalog` (customers, projects, activities with project scoping, hidden items excluded) and `required_fields`; verify fixture tests for global and project-specific activities
- [ ] 3.2 Implement UTC ↔ Kimai-local conversion with the user's time zone and minute precision; verify table-driven unit tests incl. DST changes and the different-time-zones scenario
- [ ] 3.3 Implement start, stop, create, update, delete and list; verify wiremock tests asserting request bodies (no offset in date-times)
- [ ] 3.4 Import an active Kimai timesheet when nothing runs locally (newest only, warning when several); verify unit tests

## 4. Integration

- [ ] 4.1 Register Kimai in onboarding and account settings (URL field, token field, http confirmation); verify `iced_test` tests for the setup flow and validation
- [ ] 4.2 Run the `#[ignore]` contract tests against the local Docker instance; verify all pass and record the Kimai version in `API_NOTES.md`
- [ ] 4.3 Document Kimai setup (self-hosting pointer, creating an API token, required project/activity) in `docs/providers/kimai.md`; verify the doc covers every setup field
