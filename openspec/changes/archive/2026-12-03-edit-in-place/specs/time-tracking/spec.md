## MODIFIED Requirements

### Requirement: Project choice filtered by client
The Start dialog SHALL offer the project as one searchable list of "Client / Project" items (the project alone without a client; with "· Activity" variants when the provider has activities, and "No project"), so typing a client's name narrows the list to that client's projects. Picking a project MUST set its client.

#### Scenario: Client narrows projects
- **WHEN** the user types "acme" into the project choice
- **THEN** only Acme's projects are offered

#### Scenario: Project implies client
- **WHEN** the user picks "Acme / Website"
- **THEN** the entry to start has client Acme and project Website

### Requirement: Recently used first
The Start dialog's project list SHALL list the recently used projects first (most recent first), followed by all others alphabetically.

#### Scenario: Recent project on top
- **WHEN** the user opens the project choice after tracking project "Website" yesterday
- **THEN** "Website" (with its client) appears before projects not used recently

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

### Requirement: Start dialog
The "Start…" button at the right of the top row (while no entry runs) SHALL open the start form in a modal dialog. The form SHALL show the project (with client and activity) and the start time as values that open in place on click (Enter accepts, Escape restores), and the description field. Start (with Start Pomodoro when offered) and Cancel SHALL share one row; there is no "Set time" button. Start and Cancel SHALL close the dialog; an invalid start time keeps it open and shows why.

#### Scenario: Open and start
- **WHEN** the user presses "Start…" in the main window, clicks the project value, picks a project and presses Start in the dialog
- **THEN** the entry starts and the dialog closes

#### Scenario: Cancel
- **WHEN** the Start dialog is open and the user chooses Cancel
- **THEN** the dialog closes and no entry starts

#### Scenario: One button row
- **WHEN** the Start dialog is open
- **THEN** Start and Cancel sit side by side in one row, and no "Set time" button is shown

#### Scenario: Start time in place
- **WHEN** the user clicks the start value "now (10:05)", enters 09:30 and presses Enter
- **THEN** the start value shows 09:30; pressing Escape instead keeps "now"

#### Scenario: Invalid start time
- **WHEN** the user sets a start time in the future in the Start dialog
- **THEN** the dialog stays open, shows the reason and the dialog's Start is disabled

#### Scenario: Start replaced by Stop while tracking
- **WHEN** an entry runs
- **THEN** the top row shows Stop and "Stop at…" instead of "Start…"
