# mobile-layout Specification

## Purpose

Defines how Stint's screens fit phones and tablets and how they are used by touch: widths, control sizes, editing without a hardware keyboard, and system areas.

## Requirements

### Requirement: Fits phone widths
On mobile every screen and dialog SHALL be usable at widths from 320 px without horizontal scrolling and without cut-off controls. Names and descriptions too long for the width SHALL be shortened, with the full text visible when the value is opened.

#### Scenario: Narrow phone
- **WHEN** the main screen with a running entry and history is shown 320 px wide
- **THEN** the entry's time, names, description and Stop are all visible inside the screen

#### Scenario: Settings on a phone
- **WHEN** Settings is shown 320 px wide
- **THEN** every label and control is inside the screen and the page scrolls only vertically

### Requirement: Touch targets
On mobile every control SHALL have a touch area at least 44 px wide, and at least 36 px high for buttons and inputs or 30 px for the values, icons and links in a line of text, and neighbouring touch areas SHALL NOT overlap.

#### Scenario: History actions
- **WHEN** a history row is shown on a phone
- **THEN** starting it again and deleting it each have a touch area of at least 44 by 30 px that do not overlap

### Requirement: No hover needed
On mobile, information that desktop shows only in a tooltip SHALL be available by touch: why an entry is read-only or an action is off, the sync state, and what an icon does.

#### Scenario: Read-only entry
- **WHEN** the provider does not allow editing and the user taps an entry's value
- **THEN** the reason is shown

### Requirement: Editing by touch
On mobile an in-place editor SHALL show Save and Cancel. Save SHALL do what Enter does on desktop and Cancel what Escape does. A tap elsewhere SHALL roll back the edit, as on desktop. Fields for dates and times SHALL accept every character they need from the on-screen keyboard they bring up.

#### Scenario: Save a description
- **WHEN** the user taps a description, changes it and taps Save
- **THEN** the new description is saved and the keyboard closes

#### Scenario: Type a time
- **WHEN** the user taps a start time on a phone with AM/PM times
- **THEN** digits, the colon and AM or PM can all be typed

### Requirement: System areas and keyboard
On mobile, controls SHALL stay clear of notches, rounded corners and system bars in every orientation, while the background fills the screen. The focused field and its Save and Cancel SHALL stay visible above the on-screen keyboard. Turning the phone SHALL keep the open field, its text and focus, and the keyboard.

#### Scenario: Edit near the bottom
- **WHEN** the user edits the last visible history row and the keyboard opens
- **THEN** the field with Save and Cancel is visible above the keyboard

#### Scenario: Phone turned while typing
- **WHEN** the user types a description and turns the phone
- **THEN** the keyboard stays open and what is typed next goes on after the text

#### Scenario: Rotate
- **WHEN** the user turns the phone to landscape during an edit
- **THEN** the typed text is kept and no control lies under the notch

### Requirement: Entries read as groups
On mobile the lines of one history entry SHALL be clearly closer to each other than to the lines of the entries above and below it, and a thin line SHALL separate each entry from the entry or day header above it. This SHALL NOT make touch areas smaller or overlap.

#### Scenario: Entries on a phone
- **WHEN** a day with several entries is shown on a phone
- **THEN** the space between the last line of an entry and the first line of the next is at least twice the space between two lines of an entry, with a thin line in it

#### Scenario: Entry without a description
- **WHEN** a break, which has no description, is shown between other entries
- **THEN** a thin line above and below it shows which lines are its own

#### Scenario: Desktop
- **WHEN** the history is shown on a desktop
- **THEN** its rows have the same spacing as before and no lines between them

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
