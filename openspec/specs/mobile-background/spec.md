# mobile-background Specification

## Purpose

Defines what Stint does while it is in the background, suspended or ended by the system on iOS and Android, and what the user finds on return.

## Requirements

### Requirement: Tracking continues in the background
On mobile a running entry SHALL keep running, with its start time unchanged, while the app is in the background, suspended or ended by the system. Time away from the app SHALL NOT stop, pause or question an entry.

#### Scenario: Phone in the pocket
- **WHEN** an entry runs, the user locks the phone for two hours and opens the app again
- **THEN** the entry shows the full elapsed time and no question about the time away

#### Scenario: Ended by the system
- **WHEN** the system ends the app while an entry runs
- **THEN** the entry runs with the same start time when the app is opened again

### Requirement: Sync when leaving and returning
When the user leaves the app, pending changes SHALL be sent if there is a connection and the system grants the time; changes not sent SHALL stay queued. When the user returns, the app SHALL refresh the visible entries and the connection status without user action.

#### Scenario: Stop and leave
- **WHEN** the user stops an entry and at once leaves the app with a working connection
- **THEN** the stop reaches the provider without the app being opened again

#### Scenario: No connection
- **WHEN** the user leaves the app offline with pending changes
- **THEN** the changes are sent the next time the app is open with a connection

#### Scenario: Changed elsewhere
- **WHEN** an entry was changed on another device while the app was in the background
- **THEN** the change shows shortly after the user returns

### Requirement: Pomodoro in the background
On mobile an active Pomodoro SHALL continue while the app is in the background or ended by the system. On return the app SHALL be in the phase that is current at that time. As after sleep on desktop, a break that began in the background SHALL NOT stop or record the running entry.

#### Scenario: Return in a later phase
- **WHEN** a work phase ends while the app is suspended and the user returns two minutes into the break
- **THEN** the app shows the break with the correct remaining time

#### Scenario: App ended during a phase
- **WHEN** the system ends the app during a work phase and the user opens it before the phase ends
- **THEN** the same phase continues with the correct remaining time

### Requirement: Scheduled notifications
On mobile the app SHALL announce Pomodoro phase ends and a break that reached its planned duration with a system notification while it is in the background. Notifications that no longer apply SHALL be withdrawn. Tapping a notification SHALL open the app.

#### Scenario: Work phase ends in the background
- **WHEN** a work phase ends while the app is suspended
- **THEN** a notification names the next phase and its duration

#### Scenario: Stopped before the end
- **WHEN** the user stops the Pomodoro before the phase ends
- **THEN** no notification for that phase appears

### Requirement: Notification permission
The app SHALL ask for permission to send notifications only when the user first starts a Pomodoro or a break with a planned duration. Without permission everything else SHALL work, and Settings SHALL say that notifications are off.

#### Scenario: Permission refused
- **WHEN** the user refuses notifications and a phase ends
- **THEN** the Pomodoro moves on without a notification and Settings states that notifications are off for Stint
