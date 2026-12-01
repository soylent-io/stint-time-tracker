# Tasks

## 1. Access

- [ ] 1.1 Get Jibble test-environment API credentials into the main clone's `.env` (`JIBBLE_ENV=test`); confirm which plan the API needs (third-party reviews say Ultimate or Enterprise) and who can create credentials (owner/admin or members); verify the spike's token step succeeds and record the plan and role findings in `API_NOTES.md` and `docs/providers/jibble.md`

## 2. API spike

- [ ] 2.1 Run `cargo test -p tt-provider-jibble --test spike -- --ignored --nocapture` and answer every open question in `crates/tt-provider-jibble/API_NOTES.md`: past `time` on punches, `PATCH` of punch `time`, `POST /v1/HourEntries`, duplicate punch `id` response, `In` while clocked in (switch), backdated `In` inside a session, editor field on punches and hour entries, error bodies for policy and locked-period rejections, archived punches in listings, `belongsToDate` versus `TimeSheetTimeZone`; verify each answer is recorded with the date checked
- [ ] 2.2 Record wiremock fixtures from the test environment for every endpoint the provider uses, replacing the doc-based ones in `crates/tt-provider-jibble/tests/fixtures/` (update its README); verify fixtures contain no real tokens or personal data and `cargo test -p tt-provider-jibble` passes

## 3. Settle the assumptions

- [ ] 3.1 Set `SWITCH` from the spike result; verify the wiremock switch tests for the chosen strategy
- [ ] 3.2 If hour entry creation works, set `HOUR_ENTRY_CREATE = true` (hour entry mode offered, catch-up sends hour entries); verify capabilities and app tests show the mode selector
- [ ] 3.3 If an editor field exists, map it in `wire.rs`, set `EDITOR_DETECTION = true`; verify a wiremock test where a manager edit wins and an own edit is restored
- [ ] 3.4 Map Jibble's real error codes for locked periods and policy rejections to clear messages; verify fixture tests
- [ ] 3.5 Update the `jibble-provider` spec and `docs/providers/jibble.md` where an assumption failed; verify `openspec validate --specs` passes

## 4. Live checks

- [ ] 4.1 Run the `Contract tests` workflow (`workflow_dispatch`) once with repository secrets; verify it passes
- [ ] 4.2 Connect a Jibble account in the app on macOS, Windows and Linux (`JIBBLE_ENV=test`): verification shows person and organization, policy warnings appear, start/stop/edit/delete reach Jibble; record the result in the PR
