# Jibble wiremock fixtures

**Recorded from Jibble's test environment** (2026-12-02, `tests/spike.rs` with
`SPIKE_DUMP`), then anonymized: every key and value type is as recorded; ids, names,
times, notes and the organization's personal or account settings are made up, ETags are
constant and there are no tokens. Bodies: the token response, `Organizations`,
`People({id})`, `Clients`, `Projects` (with `$expand=client`), `Activities`,
`TimeEntries` (In/Out punches), `People({id})/LatestTimeEntry`, `HourEntries` (list and
create), and `error_*.json` rejections (400 with `error.code` and `error.message`; the
server stack trace in `error.innererror` removed).

`pay_periods.json` is still based on the docs: the test organization has no pay
periods, so `PayPeriodSummary` returned an empty list.

Breaks (change `add-breaks`, also from docs and guesses, see `API_NOTES.md` B1–B4):
`schedules.json` (`Schedules`; break fields guessed), `person_schedule.json`
(`People({id})?$select=id,scheduleId`), `punches_with_break.json` (an `Out` punch
with `breakId`) and `break_rule_rejection.json` (error body guessed).

