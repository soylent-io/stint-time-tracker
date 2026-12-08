# Design

## Context

`StartForm` (change 32) holds the project choice, the chosen start (`custom`, or the open time inputs) and the description, validated with `tt_core::timer::check_start`. It was shown as a modal dialog over the main window. The running entry is shown in the top row by `running_entry::summary` (elapsed and "since", names, description, each a value that opens in place) and `running_entry::actions` (Stop over "Stop at…").

## Decisions

### Same state, new view

`StartForm` keeps its state and messages; only the view changes. `start_form::top` returns the view's three parts of the main window (checking once per frame). Its middle uses the running entry's `running_entry::layout` and `running_entry::elapsed`: the elapsed time from the chosen start (big) over "now (10:05)" or "since 09:30" (opens the start time; with Now when a time is chosen), the project names on the project's color (open the drop-down), and the description as an always-open text field (Enter = Start). Its actions are Start, Start Pomodoro (when offered) and Cancel, stacked like Stop and "Stop at…". Its notice goes under the top row where "Stop at…" puts its input: the backdating note, the reason Start is off, or the overlap choices (Use now, Start at …).

The Start view takes the top row whenever it is open, also while an entry runs (the tray item is always enabled; starting switches entries as before).

### Escape and clicks elsewhere

While the Start view is shown and no history editor is open, the main window's root is `inline_edit::root_with` with the form's dismissal: Escape sends `Msg::Escape(serial)`, a press outside sends `Msg::Away(serial)`. With a value open, Escape restores it; with none, it cancels the Start view. Closing a value bumps the serial, so the second Escape message of the same key press (the drop-down's own close and the root's) is stale and does not cancel the view. While a history editor is open, its root is used instead, so Escape only closes that editor.

Alternative considered: a separate keyboard subscription for Escape. Rejected: it would need its own rules for when an editor has the key.

### Under a dialog

While the delete confirmation or the catch-up offer covers the window, the dialog has the keys: the Start view's root is off, its open value closes, and the description takes no input (a dialog's `opaque` layer stops only the mouse).

### Opening

One `App::open_start` resets the form when the view was closed (so every opening starts at now with the last used project), sets the view open, closes a history editor, and shows the main window, focusing the description. A main window opened for it focuses the description once it exists. While nothing runs, the minute tick becomes a second tick while the Start view is open, so the elapsed time runs; with an entry running the status ticker already ticks each second.

## Known debt

The Start view's open values use their own small engine (`StartForm::editing`, its own dismissal), not `InlineEdit`, which needs an entry id. Making `InlineEdit` work on a draft would remove the second root in `main_window`; left for a later change.
