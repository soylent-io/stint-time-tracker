## RENAMED Requirements

- FROM: `### Requirement: Start dialog`
- TO: `### Requirement: Start view`

## MODIFIED Requirements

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
