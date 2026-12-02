# clockify-provider Specification

## Purpose

Lets the user connect a Clockify workspace as a time-tracking backend and keep clients, projects, tasks and time entries in sync with it.

## Requirements

### Requirement: Clockify account setup
The user SHALL be able to add a Clockify account by entering an API key and selecting one workspace from those the key can access. The data region SHALL be detected from the key (global first, then the regional hosts). The API key SHALL be stored only in the OS keychain.

#### Scenario: Valid key
- **WHEN** the user enters a valid API key and picks workspace "Acme"
- **THEN** the account is saved, its catalog loads, and the key is not present in any config or log file

#### Scenario: Invalid key
- **WHEN** the user enters an API key that Clockify rejects with 401
- **THEN** setup shows "Invalid Clockify API key" and no account is saved

#### Scenario: Regional workspace
- **WHEN** the user enters a key that only Clockify's EU host accepts
- **THEN** setup offers that key's workspaces, and the saved account uses the EU host

### Requirement: Catalog sync
The provider SHALL load non-archived clients, projects (with their client) and active tasks of the selected workspace, and present tasks as activities belonging to their project.

#### Scenario: Activities filtered by project
- **WHEN** the user selects project "Website" in the start form
- **THEN** only tasks of "Website" are offered as activities

### Requirement: Running timer
Starting tracking on a Clockify account SHALL create a Clockify time entry with the chosen start time and no end; stopping SHALL set its end time. A start time in the past SHALL be accepted.

#### Scenario: Start now and stop
- **WHEN** the user starts tracking at 09:00 and stops at 10:30
- **THEN** Clockify holds one entry from 09:00 to 10:30 with the chosen project, task and description

#### Scenario: Backdated start
- **WHEN** the user starts tracking with start time 08:15 at 09:00
- **THEN** the Clockify entry starts at 08:15 and is running

### Requirement: Adopt remote running timer
When Clockify reports a running entry for the user that the app does not know, the app SHALL show it as the account's running entry.

#### Scenario: Timer started in the web app
- **WHEN** the user starts a timer in Clockify's web app and the app next syncs
- **THEN** the app shows that entry as running with its project and description

### Requirement: Completed entry changes
The provider SHALL create, update (start, end, project, task, description) and delete completed Clockify entries to match local changes.

#### Scenario: Edit end time
- **WHEN** the user changes a synced entry's end from 10:30 to 11:00
- **THEN** the Clockify entry's end becomes 11:00

#### Scenario: Delete entry
- **WHEN** the user deletes a synced entry
- **THEN** the entry no longer exists in Clockify

### Requirement: History sync
The provider SHALL list the user's Clockify entries for a requested date range, following pagination until all entries in the range are returned.

#### Scenario: More than one page
- **WHEN** the requested range contains 450 entries
- **THEN** all 450 entries are returned to the sync engine

### Requirement: Rate limit handling
On HTTP 429 the provider SHALL retry with exponential backoff (honouring `Retry-After` when present) up to 30 seconds between attempts, then report a rate limit with the time Clockify asked to wait, so sync is delayed until then without losing the local change.

#### Scenario: Temporary rate limit
- **WHEN** Clockify answers 429 once and then 201
- **THEN** the entry is created and its sync state becomes synced

#### Scenario: Persistent rate limit
- **WHEN** Clockify keeps answering 429 beyond the retry budget
- **THEN** the entry stays locally, its change stays queued, the status bar says sync is delayed by Clockify's rate limit, and the sync engine sends it after the wait Clockify asked for (one minute when it named none)

### Requirement: Workspace rule errors
When Clockify rejects an entry because of a workspace rule (required project, task or description), the provider SHALL report Clockify's message as the entry's sync error.

#### Scenario: Project required
- **WHEN** the workspace requires a project and the user stops an entry without one
- **THEN** the entry shows a sync error containing Clockify's message
