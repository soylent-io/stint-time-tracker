# Spec Delta

## ADDED Requirements

### Requirement: Pick a date from a calendar
Clicking the date of an in-place start or end time (history rows, the running entry and the start time of the Start view) SHALL open a month calendar at that date, or at today when the field holds no valid date. Picking a day SHALL put it into the date field as `YYYY-MM-DD`, leave the time as it is and close the calendar without saving. A picked date SHALL follow the same rules as a typed one.

#### Scenario: Pick a day
- **WHEN** the user clicks an entry's start date 2026-12-29 and picks 24 in the calendar
- **THEN** the date field shows 2026-12-24, the calendar is closed, and Enter saves the entry with the old time on that day

#### Scenario: Invalid pick
- **WHEN** the user picks a day after today for the start
- **THEN** the row says the time cannot be in the future, and Enter saves nothing

### Requirement: Calendar contents and keys
The calendar SHALL show one month with its name and year, weeks starting on Monday, today and the field's date marked, and buttons for the previous and the next month. Typing a date SHALL keep working while it is open, and the calendar SHALL follow it. Down or Up SHALL mark a day, which the arrow keys and Page Up and Page Down then move; Enter SHALL pick the marked day.

#### Scenario: Another month
- **WHEN** the calendar shows December 2026 and the user presses the next-month button
- **THEN** it shows January 2027 and the date field is unchanged

#### Scenario: Type with the calendar open
- **WHEN** the calendar is open and the user types 2024-02-29 into the date field
- **THEN** the calendar shows February 2024 with the 29th as the field's date

#### Scenario: By keyboard
- **WHEN** the date field has focus and the user presses Down, Right and Enter
- **THEN** the calendar opens, the day after the field's date is marked and then picked, and a further Enter saves

### Requirement: Calendar within an edit
Escape SHALL close an open calendar and nothing else; the next Escape rolls back the edit. A click inside the calendar SHALL NOT count as one outside the edited entry.

#### Scenario: Escape with the calendar open
- **WHEN** the calendar is open and the user presses Escape twice
- **THEN** the first closes the calendar and keeps the editor with its values, and the second rolls back the edit

#### Scenario: Click in the calendar
- **WHEN** the user clicks a month button, a day or an empty spot of the calendar
- **THEN** the editor stays open

## MODIFIED Requirements

### Requirement: Enter and Escape in inline fields
In every inline field (a field that replaces a value in place: names, description, start and end time, and the project and start time of the Start view), Enter SHALL accept and save the highlighted, typed or entered value, and Escape SHALL leave the field and restore the value from before editing without saving or queuing anything. An open calendar takes these keys first (see "Calendar within an edit"). Clicking outside the edited entry SHALL behave like Escape. A save the app refuses SHALL reopen the field with the user's value and show the reason.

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
