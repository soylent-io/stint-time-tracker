## MODIFIED Requirements

### Requirement: Start dialog
The "Start…" button at the right of the top row (while no entry runs) SHALL open the start form in a modal dialog. The form SHALL show the project (with client and activity) and the start time as values that open in place on click (Enter accepts, Escape restores), and the description field. A start time typed into the open start value SHALL count as the chosen start: a click elsewhere in the dialog SHALL keep it like Enter, and Start or Start Pomodoro SHALL use it; an unreadable typed start time SHALL stay open with its reason and keep Start disabled. Closing the dialog SHALL forget the chosen start time, so each opening starts at now. Start (with Start Pomodoro when offered) and Cancel SHALL share one row; there is no "Set time" button. Start and Cancel SHALL close the dialog; an invalid start time keeps it open and shows why.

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

#### Scenario: Typed start time used without Enter
- **WHEN** the user clicks the start value "now (10:05)", enters 09:30 and presses Start without pressing Enter
- **THEN** the entry starts at 09:30

#### Scenario: Click elsewhere keeps the typed start time
- **WHEN** the user enters 09:30 into the open start value and clicks the description
- **THEN** the start value shows 09:30

#### Scenario: Cancel forgets the start time
- **WHEN** the user enters 09:30 as the start time, chooses Cancel and later opens the Start dialog again
- **THEN** the start value shows "now"

#### Scenario: Unreadable typed start time
- **WHEN** the open start value holds a time that does not read as HH:MM
- **THEN** the dialog shows why, Start is disabled, and a click elsewhere leaves the start value open

#### Scenario: Invalid start time
- **WHEN** the user sets a start time in the future in the Start dialog
- **THEN** the dialog stays open, shows the reason and the dialog's Start is disabled

#### Scenario: Start replaced by Stop while tracking
- **WHEN** an entry runs
- **THEN** the top row shows Stop and "Stop at…" instead of "Start…"
