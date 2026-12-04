## ADDED Requirements

### Requirement: Rows aligned with the day headers
Entry rows SHALL start at the same left edge as the day headers, with no indent, and each day header's total SHALL end at the same right edge as the rows' Delete buttons.

#### Scenario: Left edges
- **WHEN** the history shows a day with entries
- **THEN** each row starts where the day's header label starts

#### Scenario: Right edges
- **WHEN** the history shows a day with entries, with or without the scrollbar
- **THEN** the day's total ends where the rows' Delete buttons end
