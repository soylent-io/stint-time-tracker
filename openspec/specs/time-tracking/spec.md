# time-tracking Specification

## Purpose

Lets the user start and stop tracking time against an optional client, project and activity, with correct start and end times even when started late.

## Requirements

### Requirement: Start tracking
The app SHALL let the user start a time entry with an optional client, optional project, optional activity (only when the provider supports activities), a start date and time, and an optional description.

#### Scenario: Start with defaults
- **WHEN** the user presses Start without changing any field
- **THEN** a running entry starts now with no client, project, activity or description

#### Scenario: Start with project and description
- **WHEN** the user picks a project, enters a description and presses Start
- **THEN** the running entry has that project, the project's client and the description

### Requirement: Project choice filtered by client
When a client is chosen, the project selector SHALL list only that client's projects. When no client is chosen it SHALL list all projects. Choosing a project that belongs to a client MUST set that client.

#### Scenario: Client narrows projects
- **WHEN** the user chooses client "Acme"
- **THEN** only Acme's projects are offered

#### Scenario: Project implies client
- **WHEN** no client is chosen and the user picks a project belonging to "Acme"
- **THEN** the client field shows "Acme"

### Requirement: Recently used first
Client, project and activity selectors SHALL list the five most recently used items first, followed by all items alphabetically.

#### Scenario: Recent project on top
- **WHEN** the user opens the project selector after tracking project "Website" yesterday
- **THEN** "Website" appears in the recent section

### Requirement: Start time rules
The start time SHALL default to now. It MAY be set in the past when the provider supports backdated starts. It MUST NOT be in the future.

#### Scenario: Backdated start
- **WHEN** the user sets the start to 30 minutes ago and presses Start
- **THEN** the running entry's elapsed time begins at 30 minutes

#### Scenario: Future start rejected
- **WHEN** the user sets a start time later than now
- **THEN** Start is disabled and the form explains that the start cannot be in the future

#### Scenario: Provider without backdated start
- **WHEN** the active provider does not support backdated starts
- **THEN** the start time is fixed to now and the form says why

### Requirement: No silent overlap at start
If the chosen start is earlier than the end of the latest finished entry, the app MUST NOT start the entry silently. It SHALL offer to start at the previous entry's end instead, or cancel.

#### Scenario: Start overlaps previous entry
- **WHEN** the previous entry ended at 10:00 and the user starts at 09:45
- **THEN** the app warns and offers "Start at 10:00" or "Cancel"

### Requirement: Single running entry
At most one entry SHALL run per account. Starting while an entry runs MUST stop the running entry at the new entry's start time, then start the new entry. The new start MUST NOT be earlier than the running entry's start.

#### Scenario: Switch project
- **WHEN** entry A is running and the user starts entry B now
- **THEN** A ends now and B starts now

### Requirement: Stop tracking
The app SHALL let the user stop the running entry. The end time SHALL default to now and MAY be set to any time not before the start and not in the future. Stop and "Stop at…" SHALL sit at the right of the main window's top row, one above the other, with the same size.

#### Scenario: Stop now
- **WHEN** the user presses Stop
- **THEN** the entry ends now, appears in the history and syncs to the provider

#### Scenario: Stop earlier
- **WHEN** the user forgot to stop and sets the end to 17:00 before stopping
- **THEN** the entry ends at 17:00

#### Scenario: End before start rejected
- **WHEN** the chosen end is earlier than the start
- **THEN** Stop is disabled and the form explains why

### Requirement: Running entry display
While an entry runs, the main window's top row SHALL show the elapsed time as `HH:MM:SS` updated every second, the start time, the client, project and activity on one line, and the description. Clicking the running entry SHALL open its edit dialog (see `time-entry-editing`).

#### Scenario: Elapsed time updates
- **WHEN** an entry has run for 1 hour 5 minutes 3 seconds
- **THEN** the window shows 01:05:03 and advances each second

#### Scenario: Start time shown
- **WHEN** an entry started at 09:00 runs
- **THEN** the running entry shows its start time 09:00

#### Scenario: Click to edit
- **WHEN** the user clicks the running entry's elapsed time
- **THEN** the edit dialog opens for the running entry

### Requirement: Start again
The app SHALL let the user start a new entry from any previous entry, copying its client, project, activity and description, starting now.

#### Scenario: Start again from history
- **WHEN** the user chooses "Start again" on yesterday's entry
- **THEN** a running entry starts now with the same client, project, activity and description

### Requirement: Start dialog
The main window SHALL offer a "Start…" button at the right of its top row while no entry runs; it opens the start form in a modal dialog over the window. Starting an entry or choosing Cancel SHALL close the dialog; while the start time is invalid the dialog stays open and shows why.

#### Scenario: Open and start
- **WHEN** the user presses "Start…" in the main window, picks a project and presses Start in the dialog
- **THEN** the entry starts and the dialog closes

#### Scenario: Cancel
- **WHEN** the Start dialog is open and the user chooses Cancel
- **THEN** the dialog closes and no entry starts

#### Scenario: Invalid start time
- **WHEN** the user sets a start time in the future in the Start dialog
- **THEN** the dialog stays open, shows the reason and the dialog's Start is disabled

#### Scenario: Start replaced by Stop while tracking
- **WHEN** an entry runs
- **THEN** the top row shows Stop and "Stop at…" instead of "Start…"
