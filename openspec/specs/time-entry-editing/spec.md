# time-entry-editing Specification

## Purpose

Lets the user correct or remove existing time entries, including the running one, and have those corrections reach the provider reliably.

## Requirements

### Requirement: Edit all attributes
The app SHALL let the user edit an entry's start date and time, end date and time, client, project, activity (when supported), description, and a break's type, each in place where the entry shows it, using the same rules as the start form. There SHALL be no edit dialog.

#### Scenario: Change project and description
- **WHEN** the user changes an entry's project and then its description in place
- **THEN** the history shows the new values with a pending sync state, and the provider receives the change

#### Scenario: Change times
- **WHEN** the user moves an entry's start from 09:00 to 08:30 in place and presses Enter
- **THEN** the entry's duration grows by 30 minutes and the day total updates

#### Scenario: No dialog
- **WHEN** the user clicks any value of a history row or the running entry
- **THEN** no dialog opens over the window; the value turns into its input where it was shown

### Requirement: Edit time validation
The end MUST be later than the start, and the start MUST NOT be in the future; the end MAY be in the future. While edited times are invalid, the reason SHALL be shown in place under the edited entry and Enter SHALL NOT save.

#### Scenario: End before start
- **WHEN** the user sets the end earlier than the start
- **THEN** the row says the end must be after the start, and Enter saves nothing

#### Scenario: Future end
- **WHEN** the user sets a finished entry's end later than now
- **THEN** Enter saves the entry

#### Scenario: Future start
- **WHEN** the user sets the start later than now
- **THEN** the row says the time cannot be in the future, and Enter saves nothing

### Requirement: Overlap warning
When edited times overlap another entry, the app SHALL warn in place under the edited entry and name the overlapping entry, offering to adjust the times, save anyway or cancel, with the buttons on one line; Enter SHALL NOT save while the warning shows. Save anyway MUST NOT be offered when the entry's sync mode cannot represent overlaps.

#### Scenario: Overlap with neighbour
- **WHEN** the user extends an entry's end past the next entry's start
- **THEN** the row warns, names the next entry and offers "Adjust" and "Save anyway"

#### Scenario: Adjust
- **WHEN** the overlap warning shows and the user chooses Adjust
- **THEN** the edited times move to the other entry's boundary and stay open for saving

### Requirement: Edit the running entry
The app SHALL let the user edit the running entry's start, client, project, activity and description in place in the main window's top row. Its end MUST NOT be editable while it runs.

#### Scenario: Fix running start time
- **WHEN** the user clicks the running entry's start time, changes it to 15 minutes earlier and presses Enter
- **THEN** the elapsed time increases by 15 minutes and the change syncs

#### Scenario: No end while running
- **WHEN** the user opens the running entry's start time
- **THEN** only the start date and time are offered

### Requirement: Change sync mode
Where the provider offers more than one sync mode, the app SHALL let the user change an entry's sync mode. The app MUST remove the entry at the provider in the old mode and create it in the new mode, and MUST keep the local entry if either step fails.

#### Scenario: Switch mode
- **WHEN** the user changes a synced entry to another sync mode and saves
- **THEN** the old remote record is removed, a new one is created in the new mode, and the entry shows synced

#### Scenario: Recreate fails
- **WHEN** removal succeeds but creation in the new mode fails
- **THEN** the entry stays in the history marked failed with its data intact, and retry creates it again

### Requirement: Delete an entry
The app SHALL let the user delete an entry after confirmation. The confirmation SHALL show the entry's start time, end time and duration (`HH:MM:SS`), with no further help text. The entry MUST disappear from the history immediately and be removed at the provider through the sync queue.

#### Scenario: Confirmed delete
- **WHEN** the user deletes an entry and confirms
- **THEN** it disappears from the history and the provider deletes it

#### Scenario: Cancelled delete
- **WHEN** the user cancels the confirmation
- **THEN** nothing changes

#### Scenario: Confirmation shows times
- **WHEN** the user asks to delete an entry from 09:00 to 10:30
- **THEN** the confirmation shows the start 09:00, the end 10:30 and the duration 01:30:00, and no text about removal at the provider

### Requirement: Changes go through sync
Edits and deletes SHALL be saved locally first and sent to the provider through the sync queue, following the sync state and conflict rules of entry sync.

#### Scenario: Edit offline
- **WHEN** the user edits an entry with no network
- **THEN** the change is shown immediately as pending and sent when the network returns

### Requirement: Unsupported operations explained
When the provider does not support editing or deleting, the corresponding actions SHALL be disabled with an explanation naming the provider limit.

#### Scenario: Provider cannot delete
- **WHEN** the active provider does not support deleting entries
- **THEN** the delete action is disabled and its tooltip names the limitation

### Requirement: Linked changes shown before saving
When the provider reports that an edit also changes other entries, such as a neighbour sharing a boundary (a Jibble punch shared with the neighbouring entry) or an entry being split, the app SHALL list each affected entry with its new times in place under the edited entry before saving, and saving SHALL apply the edit and all listed changes together.

#### Scenario: Neighbour shares the boundary
- **WHEN** the provider reports that changing B's start from 10:30 to 10:15 also ends A at 10:15
- **THEN** B's row shows that A will end at 10:15 instead of 10:30, and after Enter both entries show the new times

#### Scenario: Linked change from a sync mode change
- **WHEN** a sync mode change also moves another entry
- **THEN** the row lists the moved entry with Save and Cancel, and nothing is saved until the user chooses Save

### Requirement: Click to edit
Each value of a history row or the running entry SHALL be its own click target: the client/project label, the description, the start time and the end time (the elapsed time of the running entry too). Clicking one SHALL open only that value's editor in place, with keyboard focus in it. Targets SHALL show a hover background. Icon buttons and Stop SHALL only do their own action. When the provider does not allow editing, clicking does nothing and the row's tooltip gives the reason.

#### Scenario: Click a row
- **WHEN** the user clicks a row's description
- **THEN** the description becomes a text field holding it, focused, and the rest of the row stays as it was

#### Scenario: Click a time
- **WHEN** the user clicks a row's end time
- **THEN** the start and end inputs open in place and the end time input has focus

#### Scenario: Inner button
- **WHEN** the user clicks a row's trash bin icon
- **THEN** only the delete question opens, and no editor opens

#### Scenario: Editing not allowed
- **WHEN** the provider does not allow editing and the user clicks a row's value
- **THEN** nothing opens and the row's tooltip says why

### Requirement: Inline client and project change
Clicking the client/project label of a history row or the running entry SHALL turn it into a searchable drop-down in place, listing every active project as "Client / Project" and, with activities, each "Client / Project · Activity" it allows; typed text matches all names. Picking an item SHALL save at once: the entry gets that project, its client and the picked activity; a project alone keeps an activity it allows and clears another. A break's label lists the break types instead.

#### Scenario: Pick a project
- **WHEN** the user clicks a row's label, types "acme web" and picks "Acme / Website"
- **THEN** the row shows Acme / Website at once and the change is queued for sync

#### Scenario: Pick a project with an activity
- **WHEN** the provider has activities and the user picks "Acme / Website · Design"
- **THEN** the entry gets client Acme, project Website and activity Design

#### Scenario: Activity of another project cleared
- **WHEN** an entry has the activity "Design" that belongs only to Website and the user picks "Internal"
- **THEN** the entry's project is Internal and its activity is empty

#### Scenario: Break type
- **WHEN** the user clicks a break's label and picks "Coffee"
- **THEN** the break's type is Coffee and the change is queued

#### Scenario: Read-only entry
- **WHEN** the provider does not allow editing
- **THEN** clicking the label opens nothing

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
