# Proposal

## Why

Moving an entry to another day means typing `YYYY-MM-DD` by hand. There is no way to see which day of the week a date is, or to pick it.

## What Changes

- Clicking a date in an in-place editor opens a month calendar at it. Picking a day fills the date field; saving, rolling back and typing stay as they are.
- The calendar works by mouse, keyboard and touch. Escape closes it first, a second Escape rolls back the edit.
- On a phone the first tap on a date opens the calendar instead of the on-screen keyboard; a tap on the date under the open calendar brings up the keyboard.
- It serves the history rows, the running entry and the start time of the Start view, which share the date field. "Stop at…" is not an in-place editor and stays as it is.

## Capabilities

### New Capabilities

_None._

### Modified Capabilities

- `time-entry-editing`: the calendar; what Escape and a click in it do.
- `mobile-layout`: how a date is picked and typed by touch.

## Impact

- `tt-app`: new `ui/calendar.rs`; `ui/time_input.rs`, `ui/inline_edit.rs`, `ui/start_form.rs`, `ui/icons.rs` (a forward chevron), `app.rs` and `app/screens.rs` (focus, Android's Back).
- No new dependency and no change in `tt-core`: a picked date is text in the field, checked like a typed one.
- `docs/editing.md`, `docs/tracking.md`.

See `openspec/references/architecture.md` for the shared decisions.
