# Tasks

## 1. Core

- [ ] 1.1 Add Pomodoro settings (enabled, work, short break, long break, interval, break behavior) with defaults; verify defaults and persistence with a settings unit test
- [ ] 1.2 Implement the Pomodoro state machine (start, phase advance, skip, stop, long-break counting) on wall-clock `ends_at`; verify with fake-clock unit tests for every cycle scenario in `specs/pomodoro/spec.md`
- [ ] 1.3 Link to tracking: start entry when nothing runs, `pause tracking` via the shared split command; plus `record as break` via the take/end-break commands; verify with in-memory provider tests for all three break behaviors
- [ ] 1.4 Freeze/resume work countdown on idle events and advance correctly after sleep with one summary notification; verify with fake-clock tests

## 2. UI and tray

- [ ] 2.1 Add Pomodoro controls (project picker, start, skip, stop, phase + remaining) to the main window, hidden when disabled; verify with UI state unit tests
- [ ] 2.2 Enable the reserved tray menu items (Start Pomodoro / Skip / Stop Pomodoro) when enabled; verify with the tray menu snapshot test
- [ ] 2.3 Override tray title/tooltip/icon during phases (remaining `MM:SS`, or minutes rounded up with seconds off; break icon); verify with `TrayStatus::derive` unit tests
- [ ] 2.4 Send phase-end notifications via `notify-rust`; verify manually on macOS, Windows and Linux and record in the PR; unit-test notification title/body per phase and that exactly one fires per phase end (one summary after sleep) with a fake notifier
- [ ] 2.5 Document Pomodoro settings and break behavior (including Jibble clock-in/out side effect of `pause tracking`) in `docs/pomodoro.md`; verify all settings are listed
