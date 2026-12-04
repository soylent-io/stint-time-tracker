## MODIFIED Requirements

### Requirement: Settings label column
Every Settings line that pairs a label with a control SHALL put its label in one column, so the controls start at the same position right after it. The column SHALL be as wide as the widest such label in the OS's own font and text size plus one pixel (rounded up to a whole pixel), so every label stays on one line.

#### Scenario: Theme aligned
- **WHEN** the Settings window is shown
- **THEN** the Theme drop-down starts at the same position as the Idle, Screen lock and Account drop-downs

#### Scenario: Column fits the widest label
- **WHEN** the Settings window is shown with Pomodoro on
- **THEN** each label is on one line and the label column is at most two pixels wider than the widest label

#### Scenario: Lines in the column
- **WHEN** the Settings window or one of its dialogs shows Theme, the Away rows, the Pomodoro durations, interval or break behavior, Account, Default sync mode, the local catalog's Client or Projects line, the client dialog's Name, or the add-account dialog's Provider or Organization
- **THEN** that line's label is in the column and its control starts right after it
