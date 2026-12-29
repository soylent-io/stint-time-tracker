# Tracking time

The main window's top row has the reload icon (**Refresh**) at the left, the running entry (if any) in the middle, and **Start…** at the right, replaced by **Stop** and **Stop at…** while an entry runs; the history follows. **Start…** (or **Start…** in the tray menu) opens the Start dialog with the form below; **Cancel** closes it without starting.

## Starting

1. The dialog shows the **Project** (with its client, and activity when the provider has
   activities) and the **Start time** as values. Click the project to open a search field
   with a drop-down of "Client / Project" items (and "Client / Project · Activity"):
   recently used projects come first, then everything alphabetically, and typing a
   client's name narrows the list to its projects. Pick one, or **No project**, with the
   mouse or **Enter**; **Escape** or a click elsewhere keeps the previous value. The
   project defaults to the one you used last.
2. Optionally type a **Description**.
3. Press **Start** (or Enter in the description). The entry starts now and the dialog
   closes. **Start**, **Start Pomodoro** (when Pomodoro is on) and **Cancel** sit in one row.

Every field is optional unless your provider requires it; the form then says which
one is missing.

## Starting earlier (backdating)

Click the start time ("now (10:05)") and enter the date (`YYYY-MM-DD`) and time
(`HH:MM`) in your local time zone, or pick the date from the [calendar](editing.md#picking-a-date) that a click on it opens; **Enter** accepts it, **Escape** keeps the previous
value. **Now** next to a chosen time goes back to starting now.

- A start in the future is not allowed; Start stays disabled and the form says why.
- If the start is before the end of your previous entry, the form warns and offers
  **Start at <previous end>** or **Use now**. Entries never overlap silently.
- If the provider cannot start entries in the past, the start time cannot be clicked
  and the form says so (e.g. "Jibble only starts entries now.").

## Stopping

- **Stop** ends the running entry now.
- **Stop at…** lets you enter an earlier end (date and time), e.g. when you forgot to
  stop. The end cannot be before the start or in the future; Stop stays disabled and
  says why. **Cancel** goes back.

The running entry shows the elapsed time (`HH:MM:SS`, updated every second
while the window is open), its start time, its client, project and activity on one line ("Acme / Website · Design"),
and its description. Click any of them to edit it in place (see [Editing](editing.md)).

## Switching

Starting a new entry while one runs switches to it: the running entry ends at the new
entry's start, and the new one starts. The new start cannot be earlier than the running
entry's start. With Jibble in clock in/out mode a switch is one clock-in, like Jibble's
own *Switch activity*.

## Start again

**Start again** on an entry in the history (see the history view) starts a new entry
now with the same client, project, activity and description.

## Offline

Starting and stopping always work immediately, also offline; the changes reach the
provider when the connection returns (see `docs/accounts.md`).
