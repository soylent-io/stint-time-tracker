# Proposal

## Why

The maintainer wants "Start…" to show the new entry in the main window as if the running entry were being edited, instead of a separate dialog: the same layout and in-place values, with Start and Cancel where Stop and "Stop at…" are.

## What Changes

- "Start…" (the top-row button, the tray item, Start Pomodoro with nothing running, and finishing onboarding) opens and focuses the main window with the Start view in the top row: elapsed time and start (click to set the start), the project names (click for the drop-down) and the description field, already focused; Start (Start Pomodoro when offered) over Cancel at the right.
- Prefill, validation and the change-32 behaviour stay: last used project, start now, `check_start` rules, a typed start time counts without Enter, an unreadable one blocks Start; problems and the overlap choices (Use now, Start at …) show under the top row.
- Enter in the description starts; Escape with no value open cancels; Cancel and closing the window go back to now.
- The modal Start dialog is removed.

## Capabilities

### New Capabilities

_None._

### Modified Capabilities

- `time-tracking`: "Start dialog" becomes "Start view" in the main window's top row; the project list requirements name the Start view.
- `app-shell`: the top row shows the Start view while open; the dialog-button rules no longer list the Start dialog.
- `tray-menu`: "Start…" opens the main window with the Start view.
- `pomodoro`: Start Pomodoro with nothing running opens the Start view.
- `time-entry-editing`: the inline-field rule names the Start view's values.

## Impact

- `crates/tt-app/src/ui/start_form.rs` (view rewritten), `crates/tt-app/src/ui/mod.rs` (top row, no dialog), `crates/tt-app/src/app.rs` and `app/pomodoro.rs` (opening, focus, Escape, tick), tests.
