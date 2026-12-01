# Tasks

## 1. API spike

- [ ] 1.0 Add a dev-only test helper (`tt-core` `test-support` feature) that loads `.env` from the main clone (parent of `git rev-parse --git-common-dir`), else the worktree's `.env`, and a `require_env!` macro that skips `#[ignore]`d contract tests with a message when keys are missing; verify unit tests for both lookup paths with a temp git repo and that no key value is ever printed
- [ ] 1.1 Against the Jibble test environment (credentials from `.env` via the 1.0 helper), confirm: who can create API credentials (admin only or members too), how `belongsToDate` follows the organization's `TimeSheetTimeZone`, which field shows who last modified a punch or hour entry, how approved/locked pay periods are exposed, punch with past `time`, `PATCH` of punch `time`, `POST /v1/HourEntries`, response to a duplicate punch `id`, an `In` while already clocked in (switch), a backdated `In` inside an existing session, error bodies for policy and locked-period rejections; record findings in `crates/tt-provider-jibble/API_NOTES.md` and update design.md decisions if any assumption fails
- [ ] 1.2 Record wiremock fixtures for every endpoint in the design table under `crates/tt-provider-jibble/tests/fixtures/`; verify fixtures contain no real tokens or personal data

## 2. Client and auth

- [ ] 2.1 Create `tt-provider-jibble` crate with an OData HTTP client (hosts, bearer auth, `$filter`/`$select`/`$expand` builder, paging via `$skip`/`$top`); verify with unit tests on generated URLs
- [ ] 2.2 Implement token acquisition and one-shot refresh on 401; verify with wiremock tests for success, invalid credentials and 401-then-success
- [ ] 2.3 Implement `verify()` returning person, organization and org time-tracking settings; verify the policy-warning flags are derived correctly in unit tests
- [ ] 2.4 Override `ping()` with `GET People({id})/LatestTimeEntry`; verify with wiremock that a connect error, 200 and 401 map to network failure, reachable and auth error

## 3. Catalog

- [ ] 3.1 Implement `catalog()` for clients, projects (with client) and non-archived activities; verify with fixture tests, including a project without client and an archived activity

## 4. Clock in/out mode

- [ ] 4.1 Implement `start`/`stop` as `In`/`Out` punches with client-generated ids, note, project, activity, `clientType` and `platform`; verify request bodies in wiremock tests
- [ ] 4.2 Treat duplicate-id conflict as success; verify a retried punch yields one recorded request outcome; wiremock unit test where the retried request gets the duplicate-id response and the entry ends `Synced`
- [ ] 4.3 Implement `update` (patch both punches) and `delete` (archive both); verify with fixture tests, including a locked-period rejection mapped to a non-retryable error
- [ ] 4.4 Implement punch listing and the punch-timeline mapping (In→Out stop, In→In switch, running, orphan `Out`); verify with table-driven unit tests
- [ ] 4.5 Implement switch as a single `In`, with `Out` + `In` fallback selected by the spike 1.1 result; verify wiremock tests for both strategies produce the same local entries
- [ ] 4.6 Implement shared-boundary edits, split-on-backdated-start and delete of switch-bounded entries, plus `edit_impact` for the preview; verify with table-driven tests for each scenario in `specs/jibble-provider/spec.md`
- [ ] 4.7 Implement `is_foreign_change` (editor ≠ token person, or approved/locked pay period per spike 1.1); verify wiremock tests for own edit (false), manager edit (true), approved period (true)

## 5. Hour entry mode

- [ ] 5.1 Implement hour entry create/update/delete/list and duration mapping (ISO-8601, start-day dating across midnight); verify with unit and fixture tests
- [ ] 5.2 Report sync modes in `capabilities()` based on spike 1.1 results; verify the UI hides the selector when only one mode is reported; unit-test `capabilities()` for both spike outcomes

## 6. Integration

- [ ] 6.1 Register Jibble in account setup and onboarding: `setup_info()` (steps for creating API credentials, link, client ID and secret fields), default sync mode, policy warnings; verify manually on macOS, Windows and Linux with a test account; plus `iced_test` tests for required-field validation and policy-warning display
- [ ] 6.2 Poll `LatestTimeEntry` every 5 min and on wake/unlock while a clock-mode entry runs; verify with wiremock that a foreign clock-out during a running entry is archived and the entry keeps running, and that a foreign clock-in with nothing running is imported
- [ ] 6.3 Add `workflow_dispatch` contract-test job running against the Jibble test environment using repository secrets; verify it passes once manually
- [ ] 6.4 Document Jibble setup (where to create API credentials, choosing a sync mode, the mode comparison table) in `docs/providers/jibble.md`
