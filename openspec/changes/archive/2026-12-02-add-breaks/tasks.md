# Tasks

## 1. Jibble break spike

- [x] 1.1 Only with the coordinator's OK (shared test organization): against the Jibble test environment (credentials from the main clone's `.env`), find the punch shape that starts and ends a break (with and without `breakId`) and how it appears in `TimeEntries` and `LatestTimeEntry`; record it in `crates/tt-provider-jibble/API_NOTES.md` and update design.md; without the OK, record the assumed shape as unconfirmed and keep `BREAK_PUNCHES = false`
- [x] 1.2 Record wiremock fixtures for schedules with breaks, break start and break end; verify fixtures contain no personal data

## 2. Core

- [x] 2.0 Add the "Use breaks" setting (default off) gating break controls, idle-as-break and Pomodoro record-as-break, while imported breaks still show; verify settings unit tests for default and round-trip and `update()` tests that controls are hidden when off
- [x] 2.1 Add take-break / end-break commands as switches, end-break resuming the latest work entry ended at or before the break's start, and the available break types (generic "Break" fallback, local-only included); verify with in-memory provider tests for take, end (resumes previous attributes) and stop during break
- [x] 2.2 Separate work and break totals in day/range aggregation; verify with a unit test for the "day with lunch" scenario
- [x] 2.3 Add "Record idle time as break" setting and wire it into the idle state machine for `ask` and `pause`; verify fake-clock tests for every idle-related scenario in `specs/breaks/spec.md`
- [x] 2.4 Single-shot planned-duration notification; verify with a fake-clock test that exactly one notification fires on overrun

## 3. Jibble provider

- [x] 3.1 Load break types from the person's schedule into the catalog (generic "Break" fallback per spike result); verify with schedule fixtures with and without breaks
- [x] 3.2 Implement break start/end and break segments in the punch-timeline mapping behind `BREAK_PUNCHES`; report `Capabilities.breaks` when it is on; verify wiremock tests for take, end, pulled breaks made in Jibble's apps, and a break-rule rejection

## 4. UI

- [x] 4.1 Add "Take a break" (type picker when several) / "End break" to the running-entry panel next to Stop and to the tray menu after Stop, hidden when breaks are unavailable or off; verify `iced_test` tests with zero, one and two break types and the tray menu order test
- [x] 4.2 Show break state in the main window and tray (break icon, `HH:MM:SS`); verify `TrayStatus::derive` unit tests for a running break
- [x] 4.3 Show break rows and separate totals in history; allow editing start, end and type, with linked-change preview; verify `iced_test` tests for the "day with lunch" and "shorten a break" scenarios
- [x] 4.4 Document breaks and the idle-as-break setting in `docs/breaks.md`; verify every setting and the Jibble requirements are described
