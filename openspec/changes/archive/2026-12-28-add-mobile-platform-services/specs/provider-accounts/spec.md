# Spec Delta

## MODIFIED Requirements

### Requirement: Secrets stored only in the OS keychain
Account secrets (API keys, client secrets, tokens) MUST be stored only in the operating system's credential store (on iOS the Keychain; on Android encrypted with a key held by the Android Keystore). They MUST NOT appear readable in configuration files, the local database or logs. An account whose secret is missing SHALL be shown as needing attention and offer to enter the credentials again.

#### Scenario: Secret persisted in keychain
- **WHEN** an account is saved
- **THEN** its secret exists in the OS credential store and no file under the app's config or data directories contains it in readable form

#### Scenario: Credential store unavailable
- **WHEN** the OS credential store is unavailable (for example no Secret Service on Linux)
- **THEN** the account is not saved and the app names the missing service

#### Scenario: Secret missing
- **WHEN** an account exists but the credential store has no secret for it, for example after a restore on another phone
- **THEN** the account needs attention, its entries stay, and the user can enter the credentials again
