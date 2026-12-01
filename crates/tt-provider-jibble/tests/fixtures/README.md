# Jibble wiremock fixtures

**From docs, not recorded live.** Every body here is based on Jibble's published API
documentation (Postman collection at docs.api.jibble.io): the token response,
`Organizations` (settings keys), `People({id})` (`fullName`), `Clients`, `Projects`
(with `$expand=client`), `Activities`, `TimeEntries` (In/Out punches),
`People({id})/LatestTimeEntry`, `HourEntries`, `PayPeriodSummary`. Ids, names and
values are made up; no real data or tokens. `locked_rejection.json` is a guess:
Jibble's error bodies are not documented.

`Schedules` is documented but not used by Stint, so it has no fixture.

The change `verify-jibble-api` replaces these with responses recorded from Jibble's
test environment and checks every assumption listed in `../../API_NOTES.md`.
