# jibble-provider Specification

## Purpose

Connects the app to a Jibble organization so time tracked in the app is recorded in Jibble as clock-in/clock-out punches or as hour entries.

## Requirements

### Requirement: Jibble account connection
The system SHALL connect a Jibble account using an API client ID and client secret, verify them before saving, and store the secret only in the OS keychain. The verified person and organization SHALL be shown in account settings. Access tokens SHALL be kept in memory only and renewed before they expire.

#### Scenario: Valid credentials
- **WHEN** the user enters a valid client ID and secret and confirms
- **THEN** the account is saved, the secret is stored in the OS keychain, and settings show the person's name and organization

#### Scenario: Invalid credentials
- **WHEN** Jibble rejects the credentials
- **THEN** the account is not saved and the user sees that the credentials were rejected

#### Scenario: Token renewed before it expires
- **WHEN** the access token expires within a minute (Jibble's tokens last one hour)
- **THEN** the next request first obtains a new token

#### Scenario: Expired token during use
- **WHEN** a Jibble request returns 401 for a previously valid account
- **THEN** the system obtains a new token once and retries the request, and only reports an authentication error if the retry also fails

### Requirement: Jibble catalog
The system SHALL provide Jibble clients, projects and activities for selection, excluding archived items, and SHALL associate each project with its client.

#### Scenario: Projects filtered by client
- **WHEN** the user picks a client while starting an entry
- **THEN** only projects belonging to that client are offered

#### Scenario: Project without client
- **WHEN** a Jibble project has no client
- **THEN** it is offered when no client is selected

#### Scenario: Archived activity
- **WHEN** an activity is archived in Jibble
- **THEN** it is no longer offered after the next catalog refresh, and existing entries keep showing its name

### Requirement: Sync mode selection
Each Jibble account SHALL have a default sync mode, either clock in/out or hour entry, defaulting to clock in/out. The user SHALL be able to override the mode for an individual entry when starting it or creating it manually.

#### Scenario: Default mode applied
- **WHEN** the user starts an entry without choosing a mode
- **THEN** the entry uses the account's default sync mode

#### Scenario: Per-entry override
- **WHEN** the account default is clock in/out and the user selects hour entry for a new entry
- **THEN** that entry alone is synced as an hour entry

### Requirement: Clock in/out mode
In clock in/out mode, starting an entry SHALL create a Jibble `In` punch at the entry's start time with its project, activity and description as note. Stopping SHALL create an `Out` punch at the end time. Each punch SHALL use a client-generated id so retries never duplicate it.

#### Scenario: Start and stop
- **WHEN** the user starts an entry with a project and activity and later stops it
- **THEN** Jibble contains an `In` punch at the start time with that project, activity and note, and an `Out` punch at the end time

#### Scenario: Retry after network failure
- **WHEN** an `In` punch request times out and is retried after the network returns
- **THEN** Jibble contains exactly one `In` punch for the entry

#### Scenario: Backdated start rejected
- **WHEN** the user starts an entry with a past start time and Jibble rejects the punch
- **THEN** the entry is marked failed with Jibble's reason, and the user is offered to start it at the current time or switch it to hour entry mode

### Requirement: Switching in clock in/out mode
Starting an entry while a clock in/out entry runs SHALL be sent to Jibble as a switch: a single `In` punch at the new start time with the new project, activity and note, ending the previous entry at that time. If Jibble does not accept an `In` while the person is clocked in, the system SHALL instead send an `Out` punch followed by an `In` punch at the same time.

#### Scenario: Switch project
- **WHEN** an entry for project A runs since 09:00 and the user starts project B at 10:30
- **THEN** Jibble receives one `In` punch at 10:30 for project B, and the app shows A 09:00–10:30 and B running since 10:30

#### Scenario: Switch not supported
- **WHEN** the same switch happens and Jibble does not accept an `In` while clocked in
- **THEN** Jibble receives an `Out` at 10:30 followed by an `In` at 10:30 for project B, and the app shows the same two entries

### Requirement: Hour entry mode
In hour entry mode, a running entry SHALL exist only locally. On stop, the system SHALL create one Jibble hour entry with the start date, the duration, project, activity and description as note. Exact start and end times SHALL be kept locally.

#### Scenario: Stop creates hour entry
- **WHEN** the user stops an hour-entry-mode entry that ran from 09:10 to 10:40
- **THEN** Jibble contains one hour entry dated that day with a duration of 1 h 30 min, and the app still shows 09:10–10:40

#### Scenario: Entry spanning midnight
- **WHEN** an hour-entry-mode entry runs from 23:30 to 00:30 local time
- **THEN** the hour entry is dated on the start day with a duration of 1 h

### Requirement: Remote state reconciliation
The system SHALL pull Jibble punches and hour entries for the visible date range and turn each person's ordered punches into entries: an `In` starts an entry that ends at the next punch, whether `Out` or another `In` (a switch). Entries made entirely outside the app SHALL be imported. Punches made outside the app that end or split an entry the app already has SHALL be undone, because local data is authoritative.

#### Scenario: Clocked in from another device
- **WHEN** nothing runs locally, the user clocked in from the Jibble mobile app, and the next sync runs
- **THEN** the app shows a running entry with that start time, project and activity

#### Scenario: Switch made in Jibble
- **WHEN** Jibble contains `In` 09:00 project A, `In` 10:30 project B, `Out` 12:00, none known locally
- **THEN** the app imports two entries: A 09:00–10:30 and B 10:30–12:00

#### Scenario: Clocked out elsewhere while running
- **WHEN** project A runs locally and the user clocked out in the Jibble mobile app at 11:00
- **THEN** after the next sync A is still running locally and the foreign `Out` punch is archived in Jibble

#### Scenario: Orphan clock-out
- **WHEN** an `Out` punch has no preceding `In` on or before its day
- **THEN** it is ignored for entries and logged as a warning

### Requirement: Manager corrections win
Jibble's API does not name who changed a punch or hour entry, so a record Jibble marks as locked, or any entry in an approved or locked pay period, SHALL be reported as a foreign change so it replaces local data instead of being reverted. Other changes made in Jibble, including corrections by another person, SHALL be treated like the user's own changes.

#### Scenario: Locked record
- **WHEN** Jibble marks the user's punch or hour entry as locked and its values differ from local data
- **THEN** the change is reported as foreign and the local entry takes Jibble's values

#### Scenario: Approved period
- **WHEN** a pay period containing the entry is approved and its values differ from local data
- **THEN** the Jibble values are taken locally and Stint does not try to overwrite them

#### Scenario: Manager moved a clock-out
- **WHEN** a manager changed the user's `Out` punch from 18:30 to 17:30, the record is not locked and its period is open
- **THEN** the next sync restores 18:30 in Jibble, as for any change made outside the app

### Requirement: Jibble edit and delete
Editing a clock in/out entry SHALL update the punches that bound it. Editing an hour entry SHALL update that hour entry. Deleting SHALL archive the corresponding Jibble records. Changing an entry's sync mode SHALL archive the old records and create new ones.

#### Scenario: Edit times
- **WHEN** the user changes a synced clock in/out entry from 09:00–10:00 to 08:45–10:15
- **THEN** the `In` punch time becomes 08:45 and the `Out` punch time becomes 10:15

#### Scenario: Delete entry
- **WHEN** the user deletes a synced clock in/out entry whose end is an `Out` punch not shared with another entry
- **THEN** both its punches are archived in Jibble and the entry disappears from the list

#### Scenario: Edit rejected by locked period
- **WHEN** Jibble rejects an edit because the pay period is locked or approved
- **THEN** the local entry reverts to its last synced values and the user sees Jibble's reason

### Requirement: Shared punch boundaries
Entries separated by a switch share one punch. Moving that boundary SHALL change both entries, and the edit view SHALL show the neighbour's change before saving. An entry starting inside an existing entry SHALL split it, shown before saving. Deleting an entry SHALL keep a following entry's `In` punch.

#### Scenario: Move a shared boundary
- **WHEN** A 09:00–10:30 and B 10:30–12:00 share the 10:30 punch and the user changes B's start to 10:15
- **THEN** the shared punch moves to 10:15, so A becomes 09:00–10:15, and the edit view showed that A would change before saving

#### Scenario: Backdated start splits an entry
- **WHEN** project A runs since 09:00 and the user starts project B with start time 10:00
- **THEN** the app shows that A will end at 10:00 and, after confirmation, sends an `In` at 10:00 for project B

#### Scenario: Delete entry followed by a switch
- **WHEN** the user deletes A in A 09:00–10:30, B 10:30–12:00
- **THEN** A's `In` punch is archived, B's `In` at 10:30 remains, and the app shows only B 10:30–12:00

### Requirement: Organization policy warnings
On account connection and on each catalog refresh, the system SHALL read the organization's time-tracking settings. When selfie, location or device restrictions or disallowed offline punches can block API punches, the system SHALL warn the user and suggest hour entry mode.

#### Scenario: Selfie required
- **WHEN** the organization requires a selfie for clock-in
- **THEN** account settings show a warning that clock in/out may be rejected and suggest hour entry mode
