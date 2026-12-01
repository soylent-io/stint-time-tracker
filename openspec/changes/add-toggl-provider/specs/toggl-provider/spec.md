# Spec Delta

## Purpose

Connects Stint to a Toggl Track workspace so time tracked in Stint is recorded as Toggl time entries, using the public API available on every Toggl plan.

## ADDED Requirements

### Requirement: Toggl account connection
The system SHALL connect a Toggl Track account using a personal API token, verify it before saving, store it only in the OS keychain, and let the user choose the workspace when the account has more than one.

#### Scenario: Valid token
- **WHEN** the user enters a valid API token for an account with one workspace
- **THEN** the account is saved with that workspace and settings show the user name and workspace

#### Scenario: Several workspaces
- **WHEN** the account has two workspaces
- **THEN** the user picks one before the account is saved

#### Scenario: Rejected token
- **WHEN** Toggl rejects the token
- **THEN** the account is not saved and the user sees that the token was rejected

### Requirement: Toggl catalog
The system SHALL provide Toggl clients and active projects with their client. Tasks SHALL be offered as project-scoped activities only when the workspace provides them; otherwise activity selection SHALL be hidden for Toggl accounts.

#### Scenario: Workspace without tasks
- **WHEN** the workspace's plan does not include tasks
- **THEN** no activity selector is shown for that account

### Requirement: Toggl time entries
Starting SHALL create a running Toggl time entry; stopping SHALL stop it at the chosen end time. Completed entries, edits and deletes SHALL create, update and delete the matching entry with project, task and description.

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
