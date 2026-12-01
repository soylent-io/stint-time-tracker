# Tasks

## 1. Jibble break spike

- [ ] 1.1 Against the Jibble test environment (credentials from the main clone's `.env`), find the punch shape that starts and ends a break (with and without `breakId`) and how it appears in `TimeEntries` and `LatestTimeEntry`; record it in `crates/tt-provider-jibble/API_NOTES.md` and update design.md
- [ ] 1.2 Record wiremock fixtures for schedules with breaks, break start and break end; verify fixtures contain no personal data

## 2. Core

- [ ] 2.0 Add the "Use breaks" setting (default off) gating break controls, idle-as-break and Pomodoro record-as-break, while imported breaks still show; verify settings unit tests for default and round-trip and `update()` tests that controls are hidden when off
- [ ] 2.1 Add take-break / end-break commands as switches, with `resume_from` on the break entry; verify with in-memory provider tests for take, end (resumes previous attributes) and stop during break
- [ ] 2.2 Separate work and break totals in day/range aggregation; verify with a unit test for the "day with lunch" scenario
- [ ] 2.3 Add "Record idle time as break" setting and wire it into the idle state machine for `ask` and `pause`; verify fake-clock tests for every idle-related scenario in `specs/breaks/spec.md`
- [ ] 2.4 Single-shot planned-duration notification; verify with a fake-clock test that exactly one notification fires on overrun

## 3. Jibble provider

- [ ] 3.1 Load break types from the person's schedule into the catalog (generic "Break" fallback per spike result); verify with schedule fixtures with and without breaks
- [ ] 3.2 Implement break start/end and break segments in the punch-timeline mapping; report `Capabilities.breaks` from loaded types; verify wiremock tests for take, end, pulled breaks made in Jibble's apps, and a break-rule rejection

## 4. UI

- [ ] 4.1 Add "Take a break" (type picker when several) / "End break" to the main window and tray menu, hidden when `breaks` is empty; verify `iced_test` tests with zero, one and two break types
- [ ] 4.2 Show break state in the main window and tray (break icon, `HH:MM:SS`); verify `TrayStatus::derive` unit tests for a running break
- [ ] 4.3 Show break rows and separate totals in history; allow editing start, end and type, with linked-change preview; verify `iced_test` tests for the "day with lunch" and "shorten a break" scenarios
- [ ] 4.4 Document breaks and the idle-as-break setting in `docs/breaks.md`; verify every setting and the Jibble requirements are described
