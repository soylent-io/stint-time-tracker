## MODIFIED Requirements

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

### Requirement: Project label on one line
The client, project and activity of a row and of the running entry SHALL be shown on one line that never wraps, as `Client / Project` (client first; the project alone without a client) followed by ` · Activity` when there is one; a label wider than the space left is cut off at that width and its full text is shown as a tooltip.

#### Scenario: Long project name
- **WHEN** a project name is wider than the row
- **THEN** the label stays on one line, cut off at the row's width, and hovering it shows the full name

#### Scenario: Client first
- **WHEN** an entry has client Acme, project Website and activity Design
- **THEN** its label reads "Acme / Website · Design"

## ADDED Requirements

### Requirement: Aligned time inputs
When a row's times are edited in place, the start and end inputs SHALL open together, one under the other, with their date and time fields starting at the same horizontal position; with more than one sync mode, "Sync as" SHALL follow below them, aligned the same way.

#### Scenario: Start and end aligned
- **WHEN** the user clicks a row's start time
- **THEN** a Start and an End line show date and time inputs whose left edges line up
