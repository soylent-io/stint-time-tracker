# Spec Delta

## MODIFIED Requirements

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
