# Spec Delta

## Purpose

Lets the user connect the app to a time-tracking service, keeps that connection's secret safe, and keeps the service's clients, projects and activities available locally.

## ADDED Requirements

### Requirement: Add an account
The app SHALL let the user add an account by choosing a provider and entering its credentials. The app MUST verify the credentials with the provider before saving the account.

#### Scenario: Valid credentials
- **WHEN** the user enters valid credentials and confirms
- **THEN** the account is saved, shown with the provider's user and organization name, and becomes the active account

#### Scenario: Invalid credentials
- **WHEN** the provider rejects the credentials
- **THEN** no account is saved and the provider's error message is shown

#### Scenario: Provider unreachable
- **WHEN** the provider cannot be reached during verification
- **THEN** no account is saved and the app reports a network error and offers to retry

### Requirement: Secrets stored only in the OS keychain
Account secrets (API keys, client secrets, tokens) MUST be stored only in the operating system's credential store. They MUST NOT appear in configuration files, the local database or logs.

#### Scenario: Secret persisted in keychain
- **WHEN** an account is saved
- **THEN** its secret exists in the OS credential store and no file under the app's config or data directories contains it

#### Scenario: Credential store unavailable
- **WHEN** the OS credential store is unavailable (for example no Secret Service on Linux)
- **THEN** the account is not saved and the app names the missing service

### Requirement: One active account
The app SHALL track time against exactly one active account at a time. The data model MUST allow several stored accounts.

#### Scenario: Switching the active account
- **WHEN** the user selects another stored account as active
- **THEN** the start form, history and menu bar show only that account's data

### Requirement: Remove an account
The app SHALL let the user remove an account after confirmation. Removal MUST delete its secret, cached catalog, local entries and queued changes, and MUST warn when unsynced changes would be lost.

#### Scenario: Remove with pending changes
- **WHEN** the user removes an account that has queued unsynced changes
- **THEN** the confirmation states how many changes will be lost before anything is deleted

### Requirement: Catalog refresh
The app SHALL cache the active account's clients, projects and activities locally and refresh them at startup, every hour while running, and on user request. Archived items MUST NOT be offered for new entries.

#### Scenario: New project appears
- **WHEN** a project is added in the provider's web app and the catalog refreshes
- **THEN** the project is selectable in the start form

#### Scenario: Refresh while offline
- **WHEN** a catalog refresh fails because the network is unavailable
- **THEN** the previously cached catalog stays usable and the refresh is retried at the next interval

### Requirement: Capabilities drive the UI
Each provider SHALL declare which features it supports (backdated start, running timers, editing, deleting, clients, activities, sync modes). The app MUST hide or disable controls for unsupported features and MUST reject unsupported operations.

#### Scenario: Provider without activities
- **WHEN** the active provider does not support activities
- **THEN** no activity field is shown in the start and edit forms

### Requirement: Local-only provider
The app SHALL offer a local-only provider that needs no credentials, keeps entries on this computer and lets the user manage clients, projects and activities locally.

#### Scenario: Tracking without an account
- **WHEN** the user chooses the local-only provider
- **THEN** starting, stopping, listing and editing entries work with no network access
