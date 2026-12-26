# Proposal

## Why

The Today header sums only finished entries, and the running entry's time is shown apart in the top row. Nothing answers "how much have I worked today already?" without adding the two.

## What Changes

- Today's total includes the running entry and grows every second with it.
- A running break counts in the header's break time, not as work.
- The window's layout stays as it is: the total is shown in the list's Today header, which also shows when the running entry is the day's first.
- An entry running since an earlier day counts only its time since midnight today; the earlier days' totals include their share.

## Capabilities

### New Capabilities

_None._

### Modified Capabilities

- `time-entry-history`: "Grouped by day with totals" and "Entries crossing midnight" (the running entry counts).

## Impact

- `tt-core`: `history.rs` (`days` takes the running entry; `Totals::with_running` for today).
- `tt-app`: `ui/history.rs` (day headers outside the cached rows, today's total computed per view; the list model is still rebuilt only when its inputs change).
- `tt-app`: `app.rs` (reopening the window rebuilds the list, so that a new day starts at once).
- `docs/history.md`.
