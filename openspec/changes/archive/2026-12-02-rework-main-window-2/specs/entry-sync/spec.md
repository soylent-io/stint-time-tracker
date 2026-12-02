# Spec Delta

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

### Requirement: Entries waiting for catch-up
While entries wait for a dismissed catch-up question (see `provider-accounts`), the status bar SHALL show "N entries not in <provider>"; clicking it SHALL ask the catch-up question again.

#### Scenario: Entries waiting for catch-up
- **WHEN** the user answered Not now to "Sync 3 entries to Clockify?"
- **THEN** the status bar shows "3 entries not in Clockify", and clicking it asks the question again
