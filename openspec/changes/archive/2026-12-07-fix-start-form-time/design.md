# Design

## Context

`StartForm` keeps the chosen start in `custom` and the open inputs in `editing: Some(Editing::Time(input))`. Only `Msg::AcceptTime` (Enter) copied the input to `custom`; `Msg::Cancel` (Escape and any press outside the open value, sent by `inline_edit::root` on the press, before a button acts on release) dropped it; `check` and Start read only `custom`.

## Decisions

### The open time counts

`check` reads the open time inputs when they are open, else `custom`. So the dialog's error and disabled Start follow what is typed, and Start / Start Pomodoro / "Start at …" use it even if no message closed the inputs first.

### A click elsewhere keeps, Escape restores

`inline_edit::root_with` takes a separate message for a press outside the open value; `root` sends the same message for both, so the main window and Settings editors are unchanged. The start form sends `Msg::Away` for a press outside: a readable time is kept as with Enter, an unreadable one stays open (with its message) so Start cannot silently start now. The project drop-down closes unchanged on either, as before.

Alternative considered: marking the dialog buttons as part of the open value so the Start press does not close it. Rejected: clicking the description first would still drop the typed time.
