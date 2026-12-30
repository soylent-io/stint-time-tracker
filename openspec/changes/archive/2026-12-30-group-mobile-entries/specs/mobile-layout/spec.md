## ADDED Requirements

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
