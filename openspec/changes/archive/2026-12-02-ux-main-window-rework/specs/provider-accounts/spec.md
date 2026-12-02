# Spec Delta

## MODIFIED Requirements

### Requirement: First-run onboarding
On the first launch with no account configured, the app SHALL show a welcome dialog offering: connect a provider (chosen from a drop-down list of the available providers) or continue without an account. The dialog SHALL appear only once; it can be skipped, and every step stays available in account settings.

#### Scenario: First launch
- **WHEN** the app starts for the first time with no accounts
- **THEN** the welcome dialog offers a provider drop-down listing every available provider (e.g. "Jibble") and "Continue without an account"

#### Scenario: Continue without an account
- **WHEN** the user chooses "Continue without an account"
- **THEN** the app uses the local-only provider and the welcome dialog does not appear on later launches

#### Scenario: Skipped
- **WHEN** the user closes the welcome dialog without choosing
- **THEN** the app uses the local-only provider and the dialog does not appear again

## ADDED Requirements

### Requirement: Provider drop-down
Wherever the user picks a provider to connect (welcome dialog, Add account), the app SHALL offer the available providers in one drop-down list, sorted alphabetically by display name (ignoring case); picking one SHALL show that provider's setup steps and credential fields.

#### Scenario: Pick a provider
- **WHEN** the user opens the provider drop-down and picks "Jibble"
- **THEN** Jibble's setup steps, link and credential fields are shown

#### Scenario: Alphabetical order
- **WHEN** the providers Toggl Track, Jibble, solidtime and Clockify are available and the user opens the drop-down
- **THEN** they are listed as Clockify, Jibble, solidtime, Toggl Track

### Requirement: Add account dialog
In Settings, "Add account" and re-entering credentials for an account SHALL open a modal dialog over the Settings window holding the provider drop-down and the connection steps, with Cancel. The dialog SHALL close when the account is saved or the user cancels.

#### Scenario: Add an account
- **WHEN** the user presses "Add account" in Settings
- **THEN** a modal dialog opens with the provider drop-down and Cancel, and the rest of Settings cannot be used until it closes

#### Scenario: Saved
- **WHEN** the user finishes connecting a provider in the dialog
- **THEN** the account is saved, the dialog closes and the account appears in the Settings account list
