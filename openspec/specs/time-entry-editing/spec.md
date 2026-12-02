# time-entry-editing Specification

## Purpose

Lets the user correct or remove existing time entries, including the running one, and have those corrections reach the provider reliably.

## Requirements

### Requirement: Edit all attributes
The app SHALL let the user edit an entry's start date and time, end date and time, client, project, activity (when supported), and description, using the same selectors and rules as the start form.

#### Scenario: Change project and description
- **WHEN** the user changes an entry's project and description and saves
- **THEN** the history shows the new values with a pending sync state, and the provider receives the change

#### Scenario: Change times
- **WHEN** the user moves an entry's start from 09:00 to 08:30 and saves
- **THEN** the entry's duration grows by 30 minutes and the day total updates

### Requirement: Edit time validation
The end MUST be later than the start, and neither MUST be in the future. Invalid values SHALL disable Save and show the reason.

#### Scenario: End before start
- **WHEN** the user sets the end earlier than the start
- **THEN** Save is disabled and the dialog says the end must be after the start

#### Scenario: Future end
- **WHEN** the user sets the end later than now
- **THEN** Save is disabled and the dialog says the end cannot be in the future

### Requirement: Overlap warning
When edited times overlap another entry, the app SHALL warn and name the overlapping entry, offering to adjust the times or save anyway. Save anyway MUST NOT be offered when the entry's sync mode cannot represent overlaps.

#### Scenario: Overlap with neighbour
- **WHEN** the user extends an entry's end past the next entry's start
- **THEN** the dialog warns, names the next entry and offers "Adjust" and "Save anyway"

### Requirement: Edit the running entry
The app SHALL let the user edit the running entry's start, client, project, activity and description. Its end MUST NOT be editable while it runs.

#### Scenario: Fix running start time
- **WHEN** the user changes the running entry's start to 15 minutes earlier
- **THEN** the elapsed time increases by 15 minutes and the change syncs

### Requirement: Change sync mode
Where the provider offers more than one sync mode, the app SHALL let the user change an entry's sync mode. The app MUST remove the entry at the provider in the old mode and create it in the new mode, and MUST keep the local entry if either step fails.

#### Scenario: Switch mode
- **WHEN** the user changes a synced entry to another sync mode and saves
- **THEN** the old remote record is removed, a new one is created in the new mode, and the entry shows synced

#### Scenario: Recreate fails
- **WHEN** removal succeeds but creation in the new mode fails
- **THEN** the entry stays in the history marked failed with its data intact, and retry creates it again

### Requirement: Delete an entry
The app SHALL let the user delete an entry after confirmation. The confirmation SHALL show the entry's start time, end time and duration (`HH:MM:SS`). The entry MUST disappear from the history immediately and be removed at the provider through the sync queue.

#### Scenario: Confirmed delete
- **WHEN** the user deletes an entry and confirms
- **THEN** it disappears from the history and the provider deletes it

#### Scenario: Cancelled delete
- **WHEN** the user cancels the confirmation
- **THEN** nothing changes

#### Scenario: Confirmation shows times
- **WHEN** the user asks to delete an entry from 09:00 to 10:30
- **THEN** the confirmation shows the start 09:00, the end 10:30 and the duration 01:30:00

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
When the provider reports that an edit also changes other entries, such as a neighbour sharing a boundary or an entry being split, the edit view SHALL list each affected entry with its new times before saving, and saving SHALL apply the edit and all listed changes together.

#### Scenario: Neighbour shares the boundary
- **WHEN** the provider reports that changing B's start from 10:30 to 10:15 also ends A at 10:15
- **THEN** the edit view shows that A will end at 10:15 instead of 10:30, and after saving both entries show the new times

### Requirement: Click to edit
Clicking a history row or the running entry SHALL open the edit dialog for that entry. Rows and the running entry SHALL show a hover background, a pointer cursor and an "Edit entry" tooltip. Buttons inside them (start again, delete, the not-synced mark, the project label, Stop, Stop at…, break controls) SHALL only do their own action. When the provider does not allow editing, clicking does nothing and the tooltip gives the reason.

#### Scenario: Click a row
- **WHEN** the user clicks a row's description
- **THEN** the edit dialog opens for that entry

#### Scenario: Inner button
- **WHEN** the user clicks a row's trash bin icon
- **THEN** only the delete question opens, not the edit dialog

#### Scenario: Editing not allowed
- **WHEN** the provider does not allow editing and the user clicks a row
- **THEN** nothing opens and the row's tooltip says why

### Requirement: Inline client and project change
Clicking the client/project label of a history row or the running entry SHALL turn it into a searchable drop-down in place, listing every active project as "Client / Project" (or "Project" without a client) and matching typed text against both names. Picking an item SHALL save at once through the sync queue: the entry gets that project and its client, and an activity not belonging to it is cleared. Without edit permission the label stays read-only.

#### Scenario: Pick a project
- **WHEN** the user clicks a row's label, types "acme web" and picks "Acme / Website"
- **THEN** the row shows Website and Acme at once and the change is queued for sync

#### Scenario: Activity of another project cleared
- **WHEN** an entry has the activity "Design" that belongs only to Website and the user picks "Internal"
- **THEN** the entry's project is Internal and its activity is empty

#### Scenario: Read-only entry
- **WHEN** the provider does not allow editing
- **THEN** clicking the label opens nothing

### Requirement: Enter and Escape in inline fields
In every inline field (a field that replaces a label in place), Enter SHALL accept and save the highlighted or typed choice, and Escape SHALL leave the field and restore the value from before editing without saving or queuing anything. Clicking outside the field SHALL behave like Escape.

#### Scenario: Enter saves
- **WHEN** the inline drop-down highlights "Acme / Website" and the user presses Enter
- **THEN** the entry gets Website and Acme and the change is queued

#### Scenario: Escape rolls back
- **WHEN** the user typed "glob" in the inline drop-down and presses Escape
- **THEN** the label shows the old client and project again and nothing is saved or queued

#### Scenario: Click away
- **WHEN** the inline drop-down is open and the user clicks elsewhere in the window
- **THEN** the field closes with the old value and nothing is saved
