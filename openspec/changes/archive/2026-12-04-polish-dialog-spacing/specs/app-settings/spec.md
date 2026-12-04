## ADDED Requirements

### Requirement: Settings window spacing
The Settings window SHALL leave the same edge gap as the main window above its first section and below its last section.

#### Scenario: Symmetrical edges
- **WHEN** the Settings window is shown
- **THEN** the gap from the window's top to the "General" heading equals the gap from the last section to the end of the content, and both equal the main window's edge gap

### Requirement: Settings label column
Every Settings line that pairs a label with a control (Theme, the Away rows, the Pomodoro durations, interval and break behavior, Account, Default sync mode, the local catalog's Client line and its client dialog's Name, and the add-account dialog's Provider, Organization and Default sync mode) SHALL put its label in one fixed-width column, so the controls start at the same position.

#### Scenario: Theme aligned
- **WHEN** the Settings window is shown
- **THEN** the Theme drop-down starts at the same position as the Idle, Screen lock and Account drop-downs

### Requirement: Drop-down lists never cover their selector
An open drop-down list SHALL show at most five items and scroll beyond them, so it fits above or below its selector wherever the selector is, down to the smallest main, Settings and welcome window, and never covers its own selector.

#### Scenario: Selector near the bottom
- **WHEN** the user opens the Long break drop-down while it sits near the bottom of the Settings window
- **THEN** the list opens above it, ends at its top edge, and scrolls to its other choices

#### Scenario: Selector near the top
- **WHEN** the user opens the Theme drop-down at the top of the Settings window
- **THEN** the list opens below it without covering it
