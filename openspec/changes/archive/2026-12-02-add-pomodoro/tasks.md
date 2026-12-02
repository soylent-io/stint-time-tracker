# Tasks

## 1. Core

- [x] 1.1 Add Pomodoro settings (enabled, work, short break, long break, interval, break behavior) with defaults; verify defaults and persistence with a settings unit test
- [x] 1.2 Implement the Pomodoro state machine (start, phase advance, skip, stop, long-break counting) on wall-clock `ends_at`; verify with fake-clock unit tests for every cycle scenario in `specs/pomodoro/spec.md`
- [x] 1.3 Link to tracking: the phase transitions yield the commands for each break behavior (`pause tracking`: Stop, then Start of a copy; `record as break`: TakeBreak/EndBreak; `keep`: none); verify with unit tests for all three break behaviors
- [x] 1.4 Freeze/resume the work countdown when the idle machine reports inactivity or lock idle (not sleep), and advance correctly after sleep with one summary notification; verify with fake-clock tests

## 2. UI and tray

- [x] 2.1 Add the Pomodoro row under the toolbar (Start Pomodoro, or phase + remaining with Skip and Stop Pomodoro) and the "Start Pomodoro" button in the Start dialog, hidden when disabled; Start Pomodoro with nothing running opens the Start dialog; verify with UI simulator tests
- [x] 2.2 Show the reserved tray Pomodoro item when enabled (Start Pomodoro, or a Pomodoro submenu with Skip and Stop Pomodoro); verify with the tray menu test
- [x] 2.3 Override tray title/tooltip/icon during phases (remaining `MM:SS`, or minutes rounded up with seconds off; break icon); verify with `TrayStatus::derive` unit tests
- [x] 2.4 Send phase-end notifications through the app's notification effect; unit-test notification title/body per phase and that exactly one fires per phase end (one summary after sleep)
- [x] 2.5 Document Pomodoro settings and break behavior (including Jibble clock-in/out side effect of `pause tracking`) in `docs/pomodoro.md`; verify all settings are listed
