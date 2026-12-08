## MODIFIED Requirements

### Requirement: Enter and Escape in inline fields
In every inline field (a field that replaces a value in place: names, description, start and end time, and the project and start time of the Start view), Enter SHALL accept and save the highlighted, typed or entered value, and Escape SHALL leave the field and restore the value from before editing without saving or queuing anything. Clicking outside the edited entry SHALL behave like Escape. A save the app refuses SHALL reopen the field with the user's value and show the reason.

#### Scenario: Enter saves
- **WHEN** the inline drop-down highlights "Acme / Website" and the user presses Enter
- **THEN** the entry gets Website and Acme and the change is queued

#### Scenario: Escape rolls back
- **WHEN** the user typed "glob" in the inline drop-down, or changed a description or a time, and presses Escape
- **THEN** the old value shows again and nothing is saved or queued

#### Scenario: Click away
- **WHEN** an inline field is open and the user clicks elsewhere in the window, outside that entry
- **THEN** the field closes with the old value and nothing is saved

#### Scenario: Refused save
- **WHEN** core refuses a saved in-place change (e.g. another entry changed meanwhile)
- **THEN** the field opens again with the user's value and the reason is shown
