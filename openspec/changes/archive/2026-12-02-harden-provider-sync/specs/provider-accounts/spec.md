## MODIFIED Requirements

### Requirement: Capabilities drive the UI
Each provider SHALL declare which features it supports (backdated start, running timers, editing, deleting, clients, activities, sync modes). The app MUST hide or disable controls for unsupported features and MUST reject unsupported operations. The activity field SHALL be shown only when the provider supports activities and its cached catalog has an active activity, or the provider requires an activity.

#### Scenario: Provider without activities
- **WHEN** the current provider does not support activities
- **THEN** no activity field is shown in the start and edit forms

#### Scenario: Workspace without activities
- **WHEN** the current provider supports activities but its cached catalog has none that are active, and none is required
- **THEN** no activity field is shown in the start and edit forms, and it appears once a catalog refresh brings activities

### Requirement: Guided account connection
When the user connects a provider from onboarding, the dialog SHALL show that provider's setup steps with a link to where credentials are created, the credential fields, the verification result (person and organization), and the provider's default sync mode choice and policy warnings. Warnings about the credentials as typed (for example an unencrypted server URL) SHALL appear under the fields while they are entered, before verification. Finishing SHALL open the start form.

#### Scenario: Connect Jibble
- **WHEN** the user chooses "Connect Jibble", follows the steps and enters valid credentials
- **THEN** the dialog shows "Connected as" with the person's name and organization, offers the default sync mode, and finishing opens the start form

#### Scenario: Back to choices
- **WHEN** verification fails and the user goes back
- **THEN** the welcome choices are shown again and nothing is saved

#### Scenario: Warning while typing
- **WHEN** the user types a credential the provider warns about
- **THEN** the warning appears under the fields at once, without a request to the provider, and disappears when the value is corrected
