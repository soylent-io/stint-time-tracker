# Proposal

## Why

The maintainer reports that editing the start time in the "Start…" dialog does not take effect: the entry still starts now. A typed time only counts after Enter. Any click outside the open time inputs (the Start button included: its press arrives before the button acts) closes them and drops the typed time, so Start starts now without a word.

## What Changes

- While the start time is open in the Start dialog, Start and Start Pomodoro use the typed time; an unreadable typed time disables them and shows why (the existing message), instead of starting now.
- A click elsewhere in the Start dialog keeps a readable typed start time (as Enter does) and leaves an unreadable one open; Escape still restores the previous value.
- Closing the Start dialog forgets the chosen start time, so a time typed and then cancelled does not come back on the next opening.
- `inline_edit::root` can send a different message for a click elsewhere than for Escape; the other in-place editors keep rolling back on both.

## Capabilities

### New Capabilities

_None._

### Modified Capabilities

- `time-tracking`: "Start dialog" states how a typed start time is kept (Enter, a click elsewhere, Start) and restored (Escape).

## Impact

- `crates/tt-app/src/ui/start_form.rs`, `crates/tt-app/src/ui/inline_edit.rs`. Core already starts at `StartRequest::start`; no change there.
