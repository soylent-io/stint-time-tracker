# Proposal

## Why

Some users structure their work in Pomodoro cycles. Running a separate Pomodoro app next to the tracker means starting and stopping two timers; combining them keeps focus sessions and tracked time aligned.

## What Changes

- Optional Pomodoro mode, off by default (enabled in Settings).
- Cycle: work 25 min, short break 5 min, long break 15 min after every 4 work sessions; all durations and the long-break interval configurable.
- Starting a Pomodoro keeps a running entry; with nothing running it opens the Start dialog, whose "Start Pomodoro" button starts the entry and the Pomodoro together.
- Break behavior setting: keep tracking (default), pause tracking (stop at the break, start a copy at the next work phase, as idle `pause` does), or record as break (Take/End break from `add-breaks`, when breaks are in use).
- Notifications at each phase end; tray shows remaining phase time instead of elapsed time while active.
- Controls: a Pomodoro row under the main window's toolbar and the tray's Pomodoro item after the break item: start, skip phase, stop Pomodoro (tracking keeps running unless the user stops it).
- Inactivity or lock idle during a work phase pauses the Pomodoro countdown too; sleep does not (phases pass on the wall clock).

## Capabilities

### New Capabilities
- `pomodoro`: Pomodoro work/break cycles, their settings, notifications and interaction with time tracking and idle detection.

### Modified Capabilities
- `tray-menu`: the Pomodoro item is shown when Pomodoro is enabled.

## Impact

- `tt-core`: Pomodoro state machine driven by the shared clock; uses existing start/stop commands and the idle pause path.
- `tt-app`: Pomodoro row in the main window, "Start Pomodoro" in the Start dialog, the reserved tray Pomodoro item, phase title/icon in tray status, settings.
- Notifications through the app's existing notification effect (`notify-rust` underneath).
