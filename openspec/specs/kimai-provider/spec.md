# kimai-provider Specification

## Purpose

Connects Stint to a Kimai server (self-hosted or cloud) so time tracked in Stint is recorded as Kimai timesheets, without needing a paid time-tracking plan.

## Requirements

### Requirement: Kimai account connection
The system SHALL connect a Kimai account using the server URL and a personal API token, verify them before saving, and store the token only in the OS keychain. Settings SHALL show the verified user name and server.

#### Scenario: Valid token
- **WHEN** the user enters `https://kimai.example.com` and a valid API token
- **THEN** the account is saved, the token is in the OS keychain, and settings show the Kimai user name

#### Scenario: Wrong URL or token
- **WHEN** the server is unreachable or rejects the token
- **THEN** the account is not saved and the user sees whether the server or the token was the problem

#### Scenario: Plain HTTP
- **WHEN** the user enters an `http://` URL that is not `localhost`
- **THEN** the app warns that the token would be sent unencrypted as soon as the URL is entered, before verification, and requires confirmation by finishing after the warning

### Requirement: Kimai catalog
The system SHALL provide Kimai customers as clients, projects with their customer, and activities, excluding hidden or inactive ones. Project-specific activities SHALL be offered only for their project; global activities SHALL be offered for every project.

#### Scenario: Project-specific activity
- **WHEN** activity "Design" belongs only to project "Website"
- **THEN** "Design" is offered when "Website" is selected and not for other projects

#### Scenario: Global activity
- **WHEN** activity "Meeting" has no project
- **THEN** it is offered for every project

### Requirement: Required project and activity
Because Kimai timesheets need a project and an activity, the start and edit forms SHALL require both for a Kimai account and SHALL NOT send an entry without them.

#### Scenario: Start without activity
- **WHEN** the current account is Kimai and the user tries to start without an activity
- **THEN** the form asks for an activity and nothing is started

### Requirement: Kimai time entries
Starting SHALL create a Kimai timesheet without end time; stopping SHALL set its end. Completed entries, edits and deletes SHALL create, update and delete the matching timesheet. Times SHALL be exact to the minute in Kimai.

#### Scenario: Start and stop
- **WHEN** the user starts project "Website" / activity "Design" at 09:00 and stops at 10:30
- **THEN** Kimai has one timesheet 09:00–10:30 with that project, activity and the description

#### Scenario: Edit
- **WHEN** the user changes a synced entry's end from 10:30 to 11:00
- **THEN** the Kimai timesheet ends at 11:00

### Requirement: Time zone conversion
Times SHALL be sent to and read from Kimai in the Kimai user's time zone, converted from and to UTC, so the same entry shows the same wall-clock times in Stint and in Kimai's web UI.

#### Scenario: Different time zones
- **WHEN** the Kimai user's time zone is Europe/Berlin, the computer is in Asia/Tbilisi, and an entry starts at 09:00 UTC
- **THEN** Kimai shows 10:00 and Stint shows 13:00 local time for the same entry

### Requirement: Timers started in Kimai
When a pull finds an active Kimai timesheet and nothing runs locally, the system SHALL import it as the running entry.

#### Scenario: Started in the web UI
- **WHEN** the user started a timer in Kimai's web UI and nothing runs in Stint
- **THEN** after the next sync Stint shows that entry running
