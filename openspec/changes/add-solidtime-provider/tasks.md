# Tasks

## 1. Local solidtime and spike

- [ ] 1.1 Add `dev/solidtime/` with a Docker setup based on solidtime's self-hosting guide, seeded with an organization, owner and employee users, a client, projects and tasks; against it confirm every call in design.md (paths, payloads, UTC format, active endpoint, which routes an employee token may use) and record findings in `crates/tt-provider-solidtime/API_NOTES.md`; verify the instance starts and the notes cover each call
- [ ] 1.2 Record wiremock fixtures from the local instance under `crates/tt-provider-solidtime/tests/fixtures/`; verify they contain no real tokens
- [ ] 1.3 Add `SOLIDTIME_URL` and `SOLIDTIME_API_TOKEN` to `dot.env` and the test `.env` helper; verify `#[ignore]` contract tests skip with a message when they are missing

## 2. Client and account

- [ ] 2.1 Create `tt-provider-solidtime` with the HTTP client (base URL, Bearer auth, paging, 403 → per-operation "not permitted"); verify unit tests via wiremock
- [ ] 2.2 Implement `verify` (user, organizations, member id), organization choice, `ping` and `setup_info`; verify wiremock tests for one and several organizations and a rejected token

## 3. Catalog and time

- [ ] 3.1 Implement `catalog` (clients, projects, open tasks as project-scoped activities; archived/done excluded); verify fixture tests
- [ ] 3.2 Implement start, stop, create, update, delete and list in UTC; verify wiremock tests asserting request bodies
- [ ] 3.3 Import an active solidtime entry when nothing runs locally; verify unit tests

## 4. Integration

- [ ] 4.1 Register solidtime in onboarding and account settings (URL, token, organization picker); verify `iced_test` tests for the setup flow
- [ ] 4.2 Run the `#[ignore]` contract tests against the local Docker instance with owner and employee tokens; verify results recorded in `API_NOTES.md`
- [ ] 4.3 Document solidtime setup (cloud vs self-hosted, creating an API token, organization choice, role limits) in `docs/providers/solidtime.md`; verify the doc covers every setup field
