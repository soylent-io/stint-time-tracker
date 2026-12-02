## ADDED Requirements

### Requirement: Retries after a lost answer check first
When a change was sent but no definite answer arrived (no response, or a server error), the system SHALL remember that its outcome is unknown in the local store, so that it survives an app restart. The next attempt of that change MUST first look for the entry at the provider and adopt it instead of creating it a second time.

#### Scenario: Create retried after a restart
- **WHEN** creating an entry timed out, the provider had saved it, and the app is restarted before the retry
- **THEN** the retry finds the saved entry, links it, and the provider has the entry once

#### Scenario: Definite rejection
- **WHEN** the provider answered a change with a client error
- **THEN** the change is not marked as having an unknown outcome

### Requirement: Rate limits delay sync
When the provider reports that its request quota is used up, the system SHALL stop sending, pulling and refreshing the catalog for that account until the quota resets (the time the provider names, otherwise one minute), then resume without user action. The local change MUST stay queued and is not counted as a failed attempt.

#### Scenario: Quota used up
- **WHEN** the provider answers a push with a rate limit that resets in 10 minutes
- **THEN** no request is sent to that provider for 10 minutes, and the queued changes are sent afterwards

## MODIFIED Requirements

### Requirement: Connection status in the main window
The main window SHALL show the current account's connection status in a status bar at its bottom, as text with an icon (never color alone): Online; Syncing with the number of pending changes; Offline with the time it went offline and the number of waiting changes; Sync delayed by the provider's rate limit with the time sync resumes and the number of waiting changes; Provider error (rejected credentials or service failure); or Local only for the `LocalOnly` provider.

#### Scenario: Online and synced
- **WHEN** the last provider request succeeded and no changes are pending
- **THEN** the status bar at the bottom of the main window shows "Online"

#### Scenario: Offline with pending changes
- **WHEN** the network dropped at 10:42 and three changes are waiting
- **THEN** the status bar at the bottom of the main window shows "Offline since 10:42 · 3 changes waiting"

#### Scenario: Rate limited
- **WHEN** the provider's quota is used up until 11:05 and two changes are waiting
- **THEN** the status bar shows that sync is delayed by the provider's rate limit until 11:05 with 2 changes waiting, not a provider error

#### Scenario: Service error is not offline
- **WHEN** the provider answers with a server error or rejects the credentials
- **THEN** the status shows a provider error naming the provider and the reason, not "Offline"

#### Scenario: Local only
- **WHEN** no account is current (local-only mode)
- **THEN** the status shows "Local only" and never "Offline"
