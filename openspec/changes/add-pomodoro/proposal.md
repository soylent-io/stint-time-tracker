# Proposal

## Why

Some users structure their work in Pomodoro cycles. Running a separate Pomodoro app next to the tracker means starting and stopping two timers; combining them keeps focus sessions and tracked time aligned.

## What Changes

- Optional Pomodoro mode, off by default (enabled in Settings).
- Cycle: work 25 min, short break 5 min, long break 15 min after every 4 work sessions; all durations and the long-break interval configurable.
- Starting a Pomodoro starts time tracking with a chosen project if nothing runs; a running entry is kept.
- Break behavior setting: keep tracking (default), pause tracking (same split semantics as idle `pause` from `add-idle-detection`), or record as break (provider breaks from `add-breaks`, when supported).
- Notifications at each phase end; tray shows remaining phase time instead of elapsed time while active.
- Controls: start, skip phase, stop Pomodoro (tracking keeps running unless the user stops it).
- Idle during a work phase pauses the Pomodoro countdown too.

## Capabilities

### New Capabilities
- `pomodoro`: Pomodoro work/break cycles, their settings, notifications and interaction with time tracking and idle detection.

### Modified Capabilities

## Impact

- `tt-core`: Pomodoro state machine driven by the shared clock; uses existing start/stop commands and the idle pause path.
- `tt-app`: Pomodoro controls in the main window, enabling the reserved tray menu items from `add-menu-bar`, phase title/icon in tray status (`add-tray-status`), settings.
- Notifications via `notify-rust` (see `openspec/references/architecture.md` — Stack).
