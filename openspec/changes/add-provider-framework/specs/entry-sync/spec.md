# Spec Delta

## Purpose

Keeps time entries in the local store and the provider in agreement, so the app works offline and never loses or silently drops a change.

## ADDED Requirements

### Requirement: Local-first changes
Every create, start, stop, edit and delete SHALL be saved locally first and shown immediately, then sent to the provider in the background.

#### Scenario: Start while offline
- **WHEN** the user starts tracking with no network connection
- **THEN** the running entry appears immediately with a pending sync state

### Requirement: Ordered retry with backoff
Unsent changes SHALL be retried automatically with increasing delay, capped at 15 minutes. Changes to the same entry MUST reach the provider in the order they were made.

#### Scenario: Network returns
- **WHEN** the network becomes available after an offline period
- **THEN** queued changes are sent in order and their entries become synced

#### Scenario: Start before stop
- **WHEN** an entry was started and stopped while offline
- **THEN** the provider receives the start before the stop

### Requirement: Per-entry sync state
Each entry SHALL show whether it is synced, pending or failed. A failed entry MUST show the provider's error and offer retry.

#### Scenario: Provider rejects a change
- **WHEN** the provider rejects a change with a non-retryable error
- **THEN** the entry is marked failed with the error text, automatic retries stop for it, and the user can retry or edit it

### Requirement: Errors are never silent
Provider and network errors SHALL be reported to the user and logged. Authentication failures MUST mark the account as needing attention.

#### Scenario: Credentials revoked
- **WHEN** the provider answers a sync request with an authentication error that a credential refresh does not fix
- **THEN** the account is marked as needing attention, syncing pauses, and the settings window prompts for new credentials

### Requirement: Pull and merge remote entries
The app SHALL fetch the provider's entries for the date range being viewed and merge them with local entries by remote id. Remote entries unknown locally MUST be added; synced local entries missing remotely MUST be removed locally.

#### Scenario: Entry created in the web app
- **WHEN** an entry for today was created in the provider's web app and the list refreshes
- **THEN** it appears in the history

#### Scenario: Entry deleted in the web app
- **WHEN** a synced entry was deleted remotely and the list for its date refreshes
- **THEN** it disappears from the history

### Requirement: Conflict rule
When an entry changed both locally and remotely, the remote version SHALL win unless the local entry has unsent changes; in that case the local version MUST be sent and overwrite the remote one.

#### Scenario: Remote edit, no local changes
- **WHEN** an entry without pending local changes was edited remotely
- **THEN** the local entry takes the remote values

#### Scenario: Both edited
- **WHEN** an entry with pending local changes was also edited remotely
- **THEN** the local values are sent and replace the remote ones

### Requirement: Durable local store
Entries and queued changes SHALL survive app restarts and crashes. The store MUST be upgraded automatically between app versions and the app MUST refuse to open a store written by a newer version.

#### Scenario: Crash with pending changes
- **WHEN** the app quits unexpectedly with queued changes
- **THEN** after restart the changes are still queued and are sent

#### Scenario: Downgrade
- **WHEN** an older app version opens a store created by a newer version
- **THEN** it shows an error and does not modify the store

### Requirement: Connection status in the main window
The main window SHALL show the active account's connection status at its top, as text with an icon (never color alone): Online; Syncing with the number of pending changes; Offline with the time it went offline and the number of waiting changes; Provider error (rejected credentials or service failure); or Local only for the `LocalOnly` provider.

#### Scenario: Online and synced
- **WHEN** the last provider request succeeded and no changes are pending
- **THEN** the top of the main window shows "Online"

#### Scenario: Offline with pending changes
- **WHEN** the network dropped at 10:42 and three changes are waiting
- **THEN** the top of the main window shows "Offline since 10:42 · 3 changes waiting"

#### Scenario: Service error is not offline
- **WHEN** the provider answers with a server error or rejects the credentials
- **THEN** the status shows a provider error naming the provider and the reason, not "Offline"

#### Scenario: Local only
- **WHEN** the active account uses the `LocalOnly` provider
- **THEN** the status shows "Local only" and never "Offline"

### Requirement: Offline and recovery detection
The app SHALL mark the account Offline when provider requests fail at the network level (DNS, connect, TLS, timeout) twice in a row, or once followed by a failed connectivity check. While Offline, it SHALL check connectivity at least every 30 seconds and immediately after a network change, wake or unlock, and SHALL return to Online on the first successful response.

#### Scenario: Network lost
- **WHEN** an entry is started and the push fails with a connection error, and the follow-up connectivity check also fails
- **THEN** the status changes to Offline and the entry is shown as pending

#### Scenario: Single transient failure
- **WHEN** one request times out and the immediate connectivity check succeeds
- **THEN** the status stays Online

#### Scenario: Network returns
- **WHEN** the computer reconnects to Wi-Fi while Offline
- **THEN** within 30 seconds the status changes to Syncing, queued changes are pushed, and then it shows Online

### Requirement: Fresh status when the window opens
When the main window opens and the last successful provider response is older than 60 seconds, the app SHALL run a connectivity check and update the status. Until the check completes, the status SHALL show "Checking…".

#### Scenario: Window opened after a long time
- **WHEN** the main window opens and the last successful response was 20 minutes ago
- **THEN** the status shows "Checking…" and then Online or Offline according to the check

### Requirement: Retry now
Clicking the connection status while Offline or in Provider error SHALL immediately run a connectivity check and push pending changes. A rejected-credentials error SHALL offer to open the account settings.

#### Scenario: Manual retry
- **WHEN** the status is Offline and the user clicks it
- **THEN** a connectivity check runs at once and the status updates with its result

