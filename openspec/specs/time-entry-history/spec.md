# time-entry-history Specification

## Purpose

Shows the user their tracked time as a scrollable history, newest first, with enough detail to verify, correct and reuse entries.

## Requirements

### Requirement: Order by end time
The history SHALL list finished entries sorted by end time, newest first. A running entry MUST be shown above all finished entries.

#### Scenario: Newest first
- **WHEN** entry A ended at 11:00 and entry B ended at 15:00 today
- **THEN** B is listed above A

#### Scenario: Running entry pinned
- **WHEN** an entry is running
- **THEN** it is the first row, marked as running, with its elapsed time

### Requirement: Entry row content
Each row SHALL show start time, end time, duration, client, project, activity (when the provider supports activities), description and a synced / not synced indicator for the current provider (no indicator in local-only mode). Missing optional values MUST be shown as empty, not as placeholders that look like data.

#### Scenario: Entry without project
- **WHEN** an entry has no client or project
- **THEN** its row shows the times, duration and description, and leaves the client and project empty

#### Scenario: Not synced
- **WHEN** an entry is not yet synced to the current provider
- **THEN** its row shows the not-synced indicator

#### Scenario: Sync error
- **WHEN** an entry failed to sync to the current provider
- **THEN** its row shows the not-synced indicator and the error on hover or selection

### Requirement: Grouped by day with totals
Rows SHALL be grouped under day headers in the local time zone, each showing that day's total tracked time. An entry SHALL appear under the day of its end time.

#### Scenario: Day total
- **WHEN** today has entries of 1:30 and 2:00
- **THEN** today's header shows 3:30

### Requirement: Entries crossing midnight
An entry spanning midnight SHALL show both dates in its time range. Day totals MUST count only the part of the entry that falls inside each day.

#### Scenario: Overnight entry
- **WHEN** an entry runs from 23:30 to 01:15 the next day
- **THEN** its row shows "23:30 – 01:15 (+1)", the first day's total includes 0:30 and the second day's total includes 1:15

### Requirement: Local time display
All times SHALL be shown in the computer's current time zone and time format.

#### Scenario: Time zone change
- **WHEN** the system time zone changes
- **THEN** the history shows the same entries at times converted to the new zone

### Requirement: Load older entries on scroll
The history SHALL first show recent entries and load older ones as the user scrolls toward the end. It MUST indicate when it is loading and when there are no older entries.

#### Scenario: Scroll to the end
- **WHEN** the user scrolls near the bottom of the loaded entries
- **THEN** older entries load and are appended in order, including entries fetched from the provider

#### Scenario: No more history
- **WHEN** no older entries exist locally or at the provider
- **THEN** the list ends with "No older entries"

### Requirement: Refresh
The user SHALL be able to refresh the history with the Refresh button at the right of the main window's toolbar, which re-fetches all loaded date ranges from the provider. The history list has no heading of its own.

#### Scenario: Manual refresh
- **WHEN** the user presses Refresh after adding an entry in the provider's web app
- **THEN** the new entry appears in the list

### Requirement: Row actions
Each finished entry row SHALL offer "Start again". Edit and delete actions SHALL be offered when the provider supports them.

#### Scenario: Start again from a row
- **WHEN** the user chooses "Start again" on a row
- **THEN** a new entry starts now with that row's client, project, activity and description
