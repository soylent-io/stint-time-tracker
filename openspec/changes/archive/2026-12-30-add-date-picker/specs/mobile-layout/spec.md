# Spec Delta

## ADDED Requirements

### Requirement: Dates by touch
On mobile a tap on a date in an in-place editor SHALL open its calendar without the on-screen keyboard, and a further tap on the date SHALL close the calendar and bring up the keyboard for typing. The calendar SHALL fit a 320 px wide screen, clear of the system areas. When the hiding keyboard moves the row out of sight, the calendar SHALL stay open and the row SHALL be scrolled back into view. The calendar MAY cover Save and Cancel while it is open; a tap elsewhere rolls back the edit, as without it.

#### Scenario: Pick a date
- **WHEN** the user taps a start date on a 320 px wide phone
- **THEN** the calendar shows whole inside the screen, with days at least 44 px wide and 36 px high

#### Scenario: Type a date
- **WHEN** the calendar is open and the user taps the date
- **THEN** the calendar closes and the date can be typed

#### Scenario: Back
- **WHEN** the calendar is open and the user presses Android's Back
- **THEN** only the calendar closes
