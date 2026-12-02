# Tracking time

The main window's top row has the reload icon (**Refresh**) at the left, the running entry (if any) in the middle, and **Start…** at the right, replaced by **Stop** and **Stop at…** while an entry runs; the history follows. **Start…** (or **Start…** in the tray menu) opens the Start dialog with the form below; **Cancel** closes it without starting.

## Starting

1. Optionally pick a **Client**, **Project** and **Activity** (activity only when the
   provider has activities). Type to filter; the five most recently used items come
   first, then everything alphabetically. Choose **None** to leave a field empty.
   - Picking a client lists only that client's projects.
   - Picking a project that belongs to a client fills in the client.
   - The project defaults to the one you used last.
2. Optionally type a **Description**.
3. Press **Start** (or Enter in the description). The entry starts now and the dialog closes.

Every field is optional unless your provider requires it; the form then says which
one is missing.

## Starting earlier (backdating)

Press **Set time** next to "Start: now" and enter the date (`YYYY-MM-DD`) and time
(`HH:MM`) in your local time zone. **Now** goes back to starting now.

- A start in the future is not allowed; Start stays disabled and the form says why.
- If the start is before the end of your previous entry, the form warns and offers
  **Start at <previous end>** or **Use now**. Entries never overlap silently.
- If the provider cannot start entries in the past, **Set time** is disabled and the
  form says so (e.g. "Jibble only starts entries now.").

## Stopping

- **Stop** ends the running entry now.
- **Stop at…** lets you enter an earlier end (date and time), e.g. when you forgot to
  stop. The end cannot be before the start or in the future; Stop stays disabled and
  says why. **Cancel** goes back.

The running entry shows the elapsed time (`HH:MM:SS`, updated every second
while the window is open), its start time, its project, client and activity on one line,
and its description. Click it to edit it, or click its project label to change client and project inline (see [Editing](editing.md)).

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
