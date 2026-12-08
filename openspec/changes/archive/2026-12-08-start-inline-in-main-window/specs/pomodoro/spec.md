## MODIFIED Requirements

### Requirement: Start links to time tracking
Starting a Pomodoro SHALL start a work phase. If an entry is running, it SHALL keep it. If no entry is running, Start Pomodoro SHALL open the Start view, whose "Start Pomodoro" button (shown while Pomodoro is on) starts the entry and the work phase together.

#### Scenario: Nothing running
- **WHEN** nothing is running, the user chooses Start Pomodoro, picks "Website" in the Start view and presses "Start Pomodoro"
- **THEN** a work phase begins and an entry for "Website" starts at the same time

#### Scenario: Already tracking
- **WHEN** an entry for "Docs" is running and the user starts a Pomodoro
- **THEN** a work phase begins and the "Docs" entry keeps running unchanged
