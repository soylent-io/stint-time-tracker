# Proposal

## Why

Jibble tracks breaks separately from work: organizations define break types per work schedule (paid or unpaid, planned duration, optional allowed time window), and timesheets and attendance count break time. Clocking out for lunch instead of taking a break distorts those reports and can trigger break rules. Users need to take and end breaks from the app, and idle time can often be recorded as a break.

## What Changes

- Entries get a kind: work or break (domain model in `openspec/references/architecture.md`). Providers report their break types; Jibble reads them from the person's work schedule.
- A "Use breaks" setting (default off) turns the feature on; breaks made in the provider's own apps are shown either way.
- "Take a break" / "End break" in the running-entry panel of the main window (next to Stop) and in the tray menu directly after Stop; a submenu when several break types exist.
- Ending a break resumes the task of the latest work entry that ended at or before the break's start (also for breaks pulled from Jibble).
- On break: tray shows the break icon and break time (`HH:MM:SS`); a notification when the planned break duration is over.
- History shows break rows with their name, separate from work totals; breaks are editable and deletable like entries.
- Idle detection: optional "Record idle time as break" for `ask` and `pause`, when the provider supports breaks.
- Jibble implementation of breaks, behind a constant until the break punch format is confirmed live. Local-only mode supports breaks with one generic "Break". Clockify: no breaks in this change (capability empty; its breaks are still shown).

## Capabilities

### New Capabilities
- `breaks`: taking, ending, showing and editing breaks, and recording idle time as a break, for providers that support breaks.

### Modified Capabilities
- `tray-menu`: the menu gains "Take a break" / "End break" after Stop.

## Impact

- `tt-core`: break commands, `BreakType` catalog, idle integration.
- `tt-provider-jibble`: break types from schedules, break start/end punches.
- `tt-app`: break controls in window and tray, break rows in history, break edit dialog, settings.
- Builds on changes 4–11 in `openspec/references/execution-plan.md`; the Pomodoro change can record its breaks as breaks.
