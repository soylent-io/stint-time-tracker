# toggl-provider Specification

## Purpose

Connects Stint to a Toggl 2.0 workspace so time tracked in Stint is recorded as Toggl time entries, using the public API available on every Toggl plan.

## Requirements

### Requirement: Toggl account connection
The system SHALL connect a Toggl 2.0 account using a personal API key, verify it before saving, store it only in the OS keychain, and let the user choose the workspace when the account has more than one.

#### Scenario: Valid key
- **WHEN** the user enters a valid API key for an account with one workspace
- **THEN** the account is saved with that workspace and settings show the organization and workspace

#### Scenario: Several workspaces
- **WHEN** the account has two workspaces
- **THEN** the user picks one before the account is saved, with the current Toggl workspace listed first

#### Scenario: Rejected key
- **WHEN** Toggl rejects the key
- **THEN** the account is not saved and the user sees that the key was rejected

#### Scenario: Key expired later
- **WHEN** a saved account's key expires or is revoked
- **THEN** the account shows that it needs attention and the user can enter a new key

### Requirement: Toggl catalog
The system SHALL provide Toggl clients and projects with their client. Tasks of a project SHALL be offered as that project's activities; while the workspace has no such tasks, activity selection SHALL be hidden for Toggl accounts.

#### Scenario: Workspace without tasks
- **WHEN** the workspace has no tasks in any project
- **THEN** no activity selector is shown for that account

### Requirement: Toggl time entries
Starting SHALL create a running Toggl time entry; stopping SHALL stop that entry at the chosen end time. Completed entries, edits and deletes SHALL create, update and delete the matching entry with project, task and description.

#### Scenario: Start and stop
- **WHEN** the user starts project "Website" at 09:00 and stops at 10:30
- **THEN** Toggl has one time entry 09:00–10:30 with that project and description

#### Scenario: Delete
- **WHEN** the user deletes a synced entry
- **THEN** the Toggl time entry is deleted

### Requirement: Timers started in Toggl
When a pull finds a running Toggl time entry and nothing runs locally, the system SHALL import it as the running entry.

#### Scenario: Started in the Toggl app
- **WHEN** the user started a timer in Toggl's web or mobile app and nothing runs in Stint
- **THEN** after the next sync Stint shows that entry running

### Requirement: Request budget
The system SHALL keep its Toggl API usage within the account's hourly request limit: it SHALL batch catalog requests, avoid polling while nothing runs, and back off when Toggl answers that the limit is reached, keeping changes queued.

#### Scenario: Limit reached
- **WHEN** Toggl answers that the hourly request limit is reached
- **THEN** pending changes stay queued, the connection status says syncing is delayed, and syncing resumes after the limit resets
