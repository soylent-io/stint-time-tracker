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
Each row SHALL show, from left to right: a synced / not synced indicator for the current provider (no indicator in local-only mode), the start time, end time and duration, then client, project, activity (when the provider supports activities) and description. Missing optional values MUST be shown as empty, not as placeholders that look like data. The synced indicator SHALL be a blue thin checkmark and the not-synced indicator a gray thin cross in a circle, each with a tooltip naming its state.

#### Scenario: Entry without project
- **WHEN** an entry has no client or project
- **THEN** its row shows the times, duration and description, and leaves the client and project empty

#### Scenario: Not synced
- **WHEN** an entry is not yet synced to the current provider
- **THEN** its row shows the not-synced indicator

#### Scenario: Sync error
- **WHEN** an entry failed to sync to the current provider
- **THEN** its row shows the not-synced indicator and the error on hover or selection

#### Scenario: Synced
- **WHEN** an entry is synced to the current provider
- **THEN** its row shows the blue checkmark and no text

#### Scenario: Sync mark first
- **WHEN** a row has a sync indicator
- **THEN** the indicator is the leftmost item of the row, before the times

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
The user SHALL be able to refresh the history with the reload icon at the far left of the main window's top row, which re-fetches all loaded date ranges from the provider and reloads the catalog. Meanwhile the connection status SHALL show "Checking…". The icon's tooltip SHALL be below it, so that it does not cover the icon. The history list has no heading of its own.

#### Scenario: Manual refresh
- **WHEN** the user presses the reload icon after adding an entry in the provider's web app
- **THEN** the new entry appears in the list

### Requirement: Row actions
Each finished entry row SHALL offer "Start again". Edit and delete actions SHALL be offered when the provider supports them. The actions SHALL be icons with tooltips: start again a thick round clockwise arrow and delete a thin trash bin; a blocked action is disabled with the reason as its tooltip. Editing is offered by clicking the row (see `time-entry-editing`), not by an icon.

#### Scenario: Start again from a row
- **WHEN** the user chooses "Start again" on a row
- **THEN** a new entry starts now with that row's client, project, activity and description

#### Scenario: Action tooltips
- **WHEN** the user hovers the trash bin icon of a row
- **THEN** a tooltip reads "Delete"

### Requirement: Row durations as HH:MM:SS
Each finished row SHALL show its duration as `HH:MM:SS`, hours at least two digits.

#### Scenario: Short entry
- **WHEN** an entry lasted 1 hour 30 minutes
- **THEN** its row shows 01:30:00

### Requirement: Project label on one line
The client, project and activity of a row and of the running entry SHALL be shown on one line that never wraps, as `Client / Project` (client first; the project alone without a client) followed by ` · Activity` when there is one; a label wider than the space left is cut off at that width and its full text is shown as a tooltip.

#### Scenario: Long project name
- **WHEN** a project name is wider than the row
- **THEN** the label stays on one line, cut off at the row's width, and hovering it shows the full name

#### Scenario: Client first
- **WHEN** an entry has client Acme, project Website and activity Design
- **THEN** its label reads "Acme / Website · Design"

### Requirement: Project colors
When the entry's project has a color in the cached catalog, its label SHALL be drawn on that color; else the client's color; else no background. The label text SHALL be black or white, whichever contrasts more with the color, in light and dark themes alike.

#### Scenario: Colored project
- **WHEN** an entry's project has the color #2da608 at the current provider
- **THEN** its label is drawn on #2da608 with the more contrasting of black or white text

#### Scenario: No color
- **WHEN** neither the project nor the client has a color (e.g. Jibble or local)
- **THEN** the label is plain text with no background

### Requirement: Scrollbar beside the rows
The history's vertical scrollbar SHALL sit in its own space at the right of the list, so it never covers row content or buttons, in light and dark themes.

#### Scenario: Long history
- **WHEN** the history is longer than the window and its scrollbar shows
- **THEN** every row's delete icon lies fully left of the scrollbar

### Requirement: Rows aligned with the day headers
Entry rows SHALL start at the same left edge as the day headers, with no indent, and each day header's total SHALL end at the same right edge as the rows' Delete buttons.

#### Scenario: Left edges
- **WHEN** the history shows a day with entries
- **THEN** each row starts where the day's header label starts

#### Scenario: Right edges
- **WHEN** the history shows a day with entries, with or without the scrollbar
- **THEN** the day's total ends where the rows' Delete buttons end

### Requirement: Aligned time inputs
When a row's times are edited in place, the start and end inputs SHALL open together, one under the other, with their date and time fields starting at the same horizontal position; with more than one sync mode, "Sync as" SHALL follow below them, aligned the same way.

#### Scenario: Start and end aligned
- **WHEN** the user clicks a row's start time
- **THEN** a Start and an End line show date and time inputs whose left edges line up

### Requirement: Scrolling repaints cleanly
While the user scrolls the history, every frame SHALL show the same pixels as a full redraw of that frame: no day header, row or icon left cut off, overlapped or drawn at an old position, on macOS, Windows and Linux, in light and dark themes.

#### Scenario: Day header passes the middle of the list
- **WHEN** the user scrolls the history in small steps so that a day header moves through the visible list
- **THEN** the header and its total are drawn whole at each step, like in a full redraw

#### Scenario: Windows keeps the last frame
- **WHEN** the window system keeps the last frame and the app repaints only the parts that changed (Windows, X11)
- **THEN** each scrolled frame matches a full redraw of it
