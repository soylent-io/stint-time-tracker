# Tasks

## 1. Suspend and resume

- [ ] 1.1 Handle `Suspended` and `Resumed`: core commands, tickers, clock; verify unit tests that a resume refreshes and shows the full elapsed time, and that no idle question follows a restart on mobile
- [ ] 1.2 Send pending changes on suspend, with extra time on iOS; verify a core test that the queue is flushed before refreshing stops, and on simulator and emulator that a stop followed at once by Home reaches a test server

## 2. Pomodoro

- [ ] 2.1 Save and restore the active Pomodoro on mobile; verify unit tests for a restart within the phase, after one phase end, after several, and with an unreadable file
- [ ] 2.2 List upcoming notices with a pure function; verify table-driven tests for work, short and long breaks, a planned break end, and nothing active

## 3. Notifications

- [ ] 3.1 Add schedule and withdraw behind a trait with a fake; verify app tests that starting, skipping, stopping and returning leave exactly the right notices scheduled
- [ ] 3.2 Implement iOS scheduling; verify on the simulator that a phase end shows while the app is suspended and tapping it opens the app
- [ ] 3.3 Implement Android scheduling with the receiver, channel and permissions; verify the same on the emulator, with and without exact alarms
- [ ] 3.4 Ask for permission on first need and show refused permission in Settings; verify unit tests with the fake and one refusal on each system

## 4. Docs

- [ ] 4.1 Document background behaviour and its limits in `docs/mobile.md`, `docs/pomodoro.md` and `docs/breaks.md`; verify against the specs
