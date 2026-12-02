# Spec Delta

## MODIFIED Requirements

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

## ADDED Requirements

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
