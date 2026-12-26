## MODIFIED Requirements

### Requirement: Grouped by day with totals
Rows SHALL be grouped under day headers in the local time zone, each showing that day's total tracked time as `HH:MM:SS`. An entry SHALL appear under the day of its end time. The totals SHALL include the running entry: today's total grows every second while an entry runs and the window is open, and a running break counts as break time, not as work. Today's header SHALL show while an entry runs, even when no entry ended today.

#### Scenario: Day total
- **WHEN** today has entries of 1:30 and 2:00
- **THEN** today's header shows 03:30:00

#### Scenario: Running entry in today's total
- **WHEN** today has finished entries of 3:30 and an entry has been running for 1:00
- **THEN** today's header shows 04:30:00, and 04:30:01 a second later

#### Scenario: Running break
- **WHEN** today has finished entries of 3:30 and a break has been running for 0:30
- **THEN** today's header shows "03:30:00 · break 00:30:00"

#### Scenario: First entry of the day
- **WHEN** an entry has been running for 1:00 and no entry ended today
- **THEN** today's header shows 01:00:00

### Requirement: Entries crossing midnight
An entry spanning midnight SHALL show both dates in its time range. Day totals MUST count only the part of the entry that falls inside each day. Every loaded day an entry covers SHALL have a day header, even when no entry ended on that day; such a header lists no rows and shows that day's share (work and breaks).

#### Scenario: Overnight entry
- **WHEN** an entry runs from 23:30 to 01:15 the next day
- **THEN** its row shows "23:30 – 01:15 (+1)", the first day's total includes 00:30:00 and the second day's total includes 01:15:00

#### Scenario: Only entry on its start day
- **WHEN** the only entry touching Monday runs from Monday 23:30 to Tuesday 01:15
- **THEN** a Monday header with no rows shows 00:30:00, and the row is listed under Tuesday

#### Scenario: Entry over several days
- **WHEN** an entry runs from Monday 22:00 to Wednesday 02:00 and no other entries exist
- **THEN** Monday shows 02:00:00, Tuesday 24:00:00 and Wednesday 02:00:00, and the row is listed under Wednesday

#### Scenario: Running since yesterday
- **WHEN** an entry has been running since yesterday 22:00 and it is 01:15
- **THEN** yesterday's total includes 02:00:00 and today's total includes 01:15:00
