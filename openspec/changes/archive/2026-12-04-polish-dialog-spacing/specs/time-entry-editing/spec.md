## MODIFIED Requirements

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
