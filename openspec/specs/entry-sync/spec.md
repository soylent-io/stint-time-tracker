# entry-sync Specification

## Purpose

Keeps time entries in the local store and the provider in agreement, so the app works offline and never loses or silently drops a change.

## Requirements

### Requirement: Local-first changes
Every create, start, stop, edit and delete SHALL be saved locally first and shown immediately, then sent to the provider in the background.

#### Scenario: Start while offline
- **WHEN** the user starts tracking with no network connection
- **THEN** the running entry appears immediately, marked not synced

### Requirement: Ordered retry with backoff
Unsent changes SHALL be retried automatically with increasing delay, capped at 15 minutes. Changes to the same entry MUST reach the provider in the order they were made.

#### Scenario: Network returns
- **WHEN** the network becomes available after an offline period
- **THEN** queued changes are sent in order and their entries become synced

#### Scenario: Start before stop
- **WHEN** an entry was started and stopped while offline
- **THEN** the provider receives the start before the stop

### Requirement: Per-provider sync state
Each entry SHALL record a sync state for every provider it is synced to: synced, pending, failed, outdated (changed locally while that provider was not current) or pending delete. The UI SHALL show one indicator per entry for the current provider only: synced or not synced (nothing in local-only mode); detailed states and other providers' states are kept for sync but not shown. A not-synced entry with an error MUST show the provider's error on hover or selection and offer retry.

#### Scenario: Only the current provider is shown
- **WHEN** an entry is synced to Jibble and outdated for Clockify, and Jibble is current
- **THEN** the entry shows only "synced"

#### Scenario: Provider rejects a change
- **WHEN** the current provider rejects a change with a non-retryable error
- **THEN** the entry shows not synced with the error text, automatic retries stop for it, and the user can retry or edit it

### Requirement: Changes sync to the current provider only
Edits and deletes SHALL apply locally at once and sync only to the current provider, without asking. Every other provider that has the entry SHALL be marked outdated (after an edit) or pending delete (after a delete) and SHALL receive the change only when it becomes current again and the user confirms the catch-up sync.

#### Scenario: Edit while Jibble is current
- **WHEN** an entry synced to Jibble and Clockify is edited while Jibble is current
- **THEN** the update is sent to Jibble and the entry is marked outdated for Clockify, with no prompt

#### Scenario: Delete while Jibble is current
- **WHEN** that entry is deleted while Jibble is current
- **THEN** it disappears from the history, is deleted in Jibble, and is kept as pending delete for Clockify until Clockify catches up

### Requirement: Errors are never silent
Provider and network errors SHALL be reported to the user and logged. Authentication failures MUST mark the account as needing attention.

#### Scenario: Credentials revoked
- **WHEN** the provider answers a sync request with an authentication error that a credential refresh does not fix
- **THEN** the account is marked as needing attention, syncing pauses, and the settings window prompts for new credentials

### Requirement: Pull and import new remote entries
The app SHALL fetch the current provider's entries for the date range being viewed. Remote entries not known locally (created in the provider's own apps) MUST be imported. Remote changes and deletions of entries the app already has MUST be taken into local data (see the conflict rule).

#### Scenario: Entry created in the web app
- **WHEN** an entry for today was created in the current provider's web app and the list refreshes
- **THEN** it appears in the history, synced to that provider

#### Scenario: Clocked in on another device
- **WHEN** nothing runs locally and the user started tracking in the provider's mobile app
- **THEN** after the next sync the app shows that entry running

#### Scenario: Stopped on another device
- **WHEN** an entry runs on the desktop and the phone, the user stops it on the desktop and opens the app on the phone again
- **THEN** after the sync that follows, the phone shows the entry stopped at the same time and does not start it again at the provider

#### Scenario: Switched on another device
- **WHEN** entry A runs here and the user stopped it and started B on another device
- **THEN** after the next sync A has its end and B runs

### Requirement: The provider is authoritative
For synced entries the current provider's version SHALL win: changes, stops and deletions made on another device or in the provider's own apps are taken into local data, and other providers that have the entry are marked outdated or pending delete. A local change not yet accepted by the provider (queued, failed, or waiting for the catch-up question) MUST NOT be overwritten; it is sent as usual. For 30 seconds after the provider accepted a change, its list may still miss it: known entries MUST NOT be changed or removed by a sync in that time, and another sync follows. Changes the provider reports as made by someone else, such as a manager's correction, or as locked by approval SHALL win even over such a change. Where the provider stores times less exactly and they are otherwise equal, the exact local times SHALL be kept.

#### Scenario: Edited in the web app
- **WHEN** an entry synced to Jibble was edited in Jibble's web app
- **THEN** after the next sync the local entry has the values from Jibble and nothing is sent back

#### Scenario: Deleted in the web app
- **WHEN** an entry synced to Jibble was deleted in Jibble's web app
- **THEN** after the next sync the entry is gone from the history

#### Scenario: Provider lists a new entry late
- **WHEN** an entry was just started here and the provider's next list does not contain it yet
- **THEN** it keeps running

#### Scenario: Unsent local change
- **WHEN** an entry was stopped here while offline and the provider still has it running
- **THEN** it stays stopped and the stop is sent when the connection returns

#### Scenario: Manager correction
- **WHEN** a manager changed an entry's end from 18:30 to 17:30 in Jibble
- **THEN** after the next sync the local entry ends at 17:30, the change is not reverted, and other providers that have the entry are marked outdated

#### Scenario: Manager deletion
- **WHEN** a manager deleted an entry in Jibble
- **THEN** after the next sync the entry is removed locally and marked pending delete for other providers that have it

### Requirement: Durable local store
Entries and queued changes SHALL survive app restarts and crashes. The store MUST be upgraded automatically between app versions and the app MUST refuse to open a store written by a newer version.

#### Scenario: Crash with pending changes
- **WHEN** the app quits unexpectedly with queued changes
- **THEN** after restart the changes are still queued and are sent

#### Scenario: Downgrade
- **WHEN** an older app version opens a store created by a newer version
- **THEN** it shows an error and does not modify the store

### Requirement: Connection status in the main window
The main window SHALL show the current account's connection status at the right of its bottom bar, as text with an icon (never color alone): Online; Syncing with the number of pending changes; Offline with the time it went offline and the number of waiting changes; Sync delayed by the provider's rate limit with the time sync resumes and the number of waiting changes; Provider error (rejected credentials or service failure); or Local only for the `LocalOnly` provider.

#### Scenario: Online and synced
- **WHEN** the last provider request succeeded and no changes are pending
- **THEN** the status bar at the bottom of the main window shows "Online" at its right edge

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
