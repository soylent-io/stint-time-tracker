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
The app SHALL let the user delete an entry after confirmation. The entry MUST disappear from the history immediately and be removed at the provider through the sync queue.

#### Scenario: Confirmed delete
- **WHEN** the user deletes an entry and confirms
- **THEN** it disappears from the history and the provider deletes it

#### Scenario: Cancelled delete
- **WHEN** the user cancels the confirmation
- **THEN** nothing changes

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

