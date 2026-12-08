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
The Start view SHALL offer the project as one searchable list of "Client / Project" items (the project alone without a client; with "· Activity" variants when the provider has activities, and "No project"), so typing a client's name narrows the list to that client's projects. Picking a project MUST set its client.

#### Scenario: Client narrows projects
- **WHEN** the user types "acme" into the project choice
- **THEN** only Acme's projects are offered

#### Scenario: Project implies client
- **WHEN** the user picks "Acme / Website"
- **THEN** the entry to start has client Acme and project Website

### Requirement: Recently used first
The Start view's project list SHALL list the recently used projects first (most recent first), followed by all others alphabetically.

#### Scenario: Recent project on top
- **WHEN** the user opens the project choice after tracking project "Website" yesterday
- **THEN** "Website" (with its client) appears before projects not used recently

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
While an entry runs, the main window's top row SHALL show the elapsed time as `HH:MM:SS` updated every second, the start time, the client, project and activity on one line as `Client / Project · Activity`, and the description. Each of these SHALL be edited in place on click (see `time-entry-editing`): the elapsed time and start time open the start time, the label opens the project choice, the description its text field.

#### Scenario: Elapsed time updates
- **WHEN** an entry has run for 1 hour 5 minutes 3 seconds
- **THEN** the window shows 01:05:03 and advances each second

#### Scenario: Start time shown
- **WHEN** an entry started at 09:00 runs
- **THEN** the running entry shows its start time 09:00

#### Scenario: Click to edit
- **WHEN** the user clicks the running entry's elapsed time
- **THEN** its start date and time inputs open in place in the top row, focused

### Requirement: Start again
The app SHALL let the user start a new entry from any previous entry, copying its client, project, activity and description, starting now.

#### Scenario: Start again from history
- **WHEN** the user chooses "Start again" on yesterday's entry
- **THEN** a running entry starts now with the same client, project, activity and description

### Requirement: Start view
"Start…" (the button at the right of the top row while no entry runs, and the tray item) SHALL open and focus the main window with the Start view in its top row, in the place and layout of the running entry: the elapsed time from the chosen start over "now (10:05)" or "since 09:30", the project (with client and activity) on its color, and the description field; at the right Start (with Start Pomodoro below it when offered) above Cancel, instead of Stop and "Stop at…". There SHALL be no Start dialog. The project SHALL default to the last used one and the start to now. The project and the start time SHALL be values that open in place on click (Enter accepts, Escape restores); the description field SHALL be open and focused, and Enter in it SHALL start. A start time typed into the open start value SHALL count as the chosen start: a click elsewhere SHALL keep it like Enter, and Start or Start Pomodoro SHALL use it; an unreadable typed start time SHALL stay open with its reason and keep Start disabled. Why Start is not possible, the overlap choices ("Use now", "Start at …") and a provider's note that it only starts entries now SHALL show under the top row. Start SHALL start the entry and close the Start view; Cancel, and Escape while no value is open, SHALL close it without starting. Closing the Start view SHALL forget the chosen start time and description, so each opening starts at now.

#### Scenario: Open and start
- **WHEN** the user presses "Start…" in the main window, clicks the project value, picks a project and presses Start
- **THEN** the entry starts and the top row shows it running with Stop and "Stop at…"

#### Scenario: In the running entry's place
- **WHEN** the user presses "Start…"
- **THEN** the top row shows "00:00:00" over "now (10:05)", the last used project and the focused description field, with Start above Cancel at the right, and no dialog is shown

#### Scenario: One button row
- **WHEN** the Start view is open
- **THEN** Start stands above Cancel at the right of the top row, both the size of Stop and "Stop at…", and no "Set time" button is shown

#### Scenario: Enter starts
- **WHEN** the Start view is open and the user types "planning" into the description and presses Enter
- **THEN** an entry with the description "planning" starts

#### Scenario: Cancel
- **WHEN** the Start view is open and the user chooses Cancel, or presses Escape with no value open
- **THEN** the top row shows "Start…" again and no entry starts

#### Scenario: Start time in place
- **WHEN** the user clicks the start value "now (10:05)", enters 09:30 and presses Enter
- **THEN** the start value shows "since 09:30"; pressing Escape instead keeps "now"

#### Scenario: Typed start time used without Enter
- **WHEN** the user clicks the start value "now (10:05)", enters 09:30 and presses Start without pressing Enter
- **THEN** the entry starts at 09:30

#### Scenario: Click elsewhere keeps the typed start time
- **WHEN** the user enters 09:30 into the open start value and clicks the description
- **THEN** the start value shows "since 09:30"

#### Scenario: Cancel forgets the start time
- **WHEN** the user enters 09:30 as the start time, chooses Cancel and later presses "Start…" again
- **THEN** the start value shows "now"

#### Scenario: Unreadable typed start time
- **WHEN** the open start value holds a time that does not read as HH:MM
- **THEN** the reason shows under it, Start is disabled, and a click elsewhere leaves the start value open

#### Scenario: Invalid start time
- **WHEN** the user sets a start time in the future in the Start view
- **THEN** the reason shows under the top row and Start is disabled

#### Scenario: Start replaced by Stop while tracking
- **WHEN** an entry runs and the Start view is closed
- **THEN** the top row shows Stop and "Stop at…" instead of "Start…"
