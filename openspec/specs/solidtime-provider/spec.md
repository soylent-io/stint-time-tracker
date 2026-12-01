# solidtime-provider Specification

## Purpose

Connects Stint to a solidtime organization (cloud or self-hosted) so time tracked in Stint is recorded as solidtime time entries, without needing a paid time-tracking plan.

## Requirements

### Requirement: solidtime account connection
The system SHALL connect a solidtime account using the server URL and a personal API token, verify them before saving, store the token only in the OS keychain, and let the user choose the organization when the account belongs to more than one.

#### Scenario: Valid token, one organization
- **WHEN** the user enters a valid server URL and token for an account with one organization
- **THEN** the account is saved with that organization and settings show the user name and organization

#### Scenario: Several organizations
- **WHEN** the account belongs to two organizations
- **THEN** the user picks one before the account is saved

#### Scenario: Rejected token
- **WHEN** the server rejects the token
- **THEN** the account is not saved and the user sees that the token was rejected

### Requirement: solidtime catalog
The system SHALL provide solidtime clients, projects with their client, and tasks as project-scoped activities, excluding archived and done items.

#### Scenario: Tasks per project
- **WHEN** project "Website" has tasks "Design" and "Build"
- **THEN** both are offered as activities only when "Website" is selected

### Requirement: solidtime time entries
Starting SHALL create a solidtime time entry without end; stopping SHALL set its end. Completed entries, edits and deletes SHALL create, update and delete the matching entry, with project, task and description.

#### Scenario: Start and stop
- **WHEN** the user starts project "Website" / task "Design" at 09:00 and stops at 10:30
- **THEN** solidtime has one time entry 09:00–10:30 with that project, task and description

#### Scenario: Delete
- **WHEN** the user deletes a synced entry
- **THEN** the solidtime time entry is deleted

### Requirement: Timers started in solidtime
When a pull finds an active solidtime time entry for the user and nothing runs locally, the system SHALL import it as the running entry.

#### Scenario: Started in the web app
- **WHEN** the user started a timer in solidtime's web app and nothing runs in Stint
- **THEN** after the next sync Stint shows that entry running

### Requirement: Role-limited tokens
When the token's role cannot use an endpoint the provider needs, the system SHALL report which operation is not permitted instead of failing silently, and SHALL keep working for the operations that are permitted.

#### Scenario: Employee token
- **WHEN** an employee's token is refused when listing organization members
- **THEN** sync of the user's own entries still works and settings explain the limitation
