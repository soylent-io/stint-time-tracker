# Breaks

Breaks are recorded as breaks rather than as clock-outs, so timesheets, attendance and break rules at the provider stay correct.

## Settings

| Setting | Where | Default | What it does |
|---|---|---|---|
| **Use breaks** | Settings → General (only when the current provider records breaks) | Off | Shows *Take a break* / *End break* in the main window and the tray menu, and allows idle time and Pomodoro breaks to be recorded as breaks |
| **Record idle time as break** | Settings → Away from the computer (only while *Use breaks* is on) | Off | For an event set to *Stop* with On return *Ask to continue* or *Continue*, being away starts a break of the first break type at the idle start instead of ending the entry |

Breaks made in the provider's own apps (e.g. the Jibble mobile app) always show in the history, even with *Use breaks* off.

## Taking and ending a break

- **Take a break**: under Stop at… in the main window's top row, and after Stop in the tray menu. With several break types it lists them with their planned duration ("Lunch — 30 min"). It is disabled while nothing runs. The running entry ends and a break of the chosen type starts at the same moment.
- **End break**: ends the break and starts a new entry with the client, project, activity and description of the last entry that ended before the break.
- **Stop** during a break ends the break; nothing runs afterwards.

While on break, the tray shows the break icon and the break's time (`HH:MM:SS`), and the main window shows the break's name and time. When a break with a planned duration reaches it, one notification says the break is over; the break keeps running until you end it. On a phone this needs the permission for notifications, asked for at the first such break ([iOS and Android](mobile.md#in-the-background)).

## Break types

| Provider | Break types |
|---|---|
| Jibble | The breaks of your work schedule (name, planned duration, paid or unpaid), refreshed with the catalog. Without schedule breaks, Jibble offers no breaks. |
| Local only | One generic "Break" |
| Clockify, Kimai, solidtime, Toggl | No breaks (Clockify breaks made in Clockify still show in the history) |

## History and editing

Break rows read "Break: Lunch" with their time and duration. Day totals show work and break time separately, e.g. `7:25 · break 0:35`; break time never counts as work. Breaks can be edited (start, end, break type) and deleted like entries. When the provider links punches (Jibble), shortening a break moves the following entry's start, and the edit view shows this before saving.

## Idle time as break

With *Record idle time as break* on:

| Setting | When you leave | When you come back |
|---|---|---|
| **Stop**, On return **Continue** | The entry ends and a break starts at idle start | The break ends; the entry continues |
| **Stop**, On return **Ask to continue** | The entry ends and a break starts at idle start | *Resume*: the break ends now. *Keep idle time*: the break is removed and the entry continues from idle start without a gap. *Assign to…*: the break is replaced by an entry for the chosen task. *Stay stopped*: the break is removed; the entry stays ended at idle start |
| **Stop**, On return **Nothing**; or **Nothing** | Unchanged (no break) | — |

Being idle during a break you took yourself changes nothing. With unpaid breaks, idle time recorded as break is not paid time.

## Jibble requirements

- Breaks need break types in your Jibble work schedule (Jibble web app → Work schedules → Breaks).
- Jibble may refuse a break outside its allowed time window; the entry then shows Jibble's message as a sync error, and you can stop instead.
- The punch format for breaks is not documented by Jibble and not yet checked against the live API, so Jibble breaks are switched off in this version (`BREAK_PUNCHES` in `crates/tt-provider-jibble`); breaks made in Jibble's apps still show in the history. See `crates/tt-provider-jibble/API_NOTES.md` (B1–B4).
