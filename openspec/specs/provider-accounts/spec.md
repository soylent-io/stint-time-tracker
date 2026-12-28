# provider-accounts Specification

## Purpose

Lets the user connect the app to a time-tracking service, keeps that connection's secret safe, and keeps the service's clients, projects and activities available locally.

## Requirements

### Requirement: Add an account
The app SHALL let the user add an account by choosing a provider and entering its credentials. The app MUST verify the credentials with the provider before saving the account.

#### Scenario: Valid credentials
- **WHEN** the user enters valid credentials and confirms
- **THEN** the account is saved, shown with the provider's user and organization name, and becomes the current account

#### Scenario: Invalid credentials
- **WHEN** the provider rejects the credentials
- **THEN** no account is saved and the provider's error message is shown

#### Scenario: Provider unreachable
- **WHEN** the provider cannot be reached during verification
- **THEN** no account is saved and the app reports a network error and offers to retry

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

### Requirement: One current provider
At most one account SHALL be current at a time; with none, the app is in local-only mode. New entries, the running timer and live sync SHALL use the current account and its catalog. The history SHALL show all entries on this computer with their sync state for the current provider only. The data model MUST allow several stored accounts.

#### Scenario: Switching the current account
- **WHEN** the user makes another stored account current
- **THEN** the start form and menu bar use that account's catalog, and the history still shows all entries with their sync state for that account

#### Scenario: Switching while tracking
- **WHEN** an entry is running and the user switches the current account
- **THEN** the app asks to stop the running entry first and does not switch unless it is stopped

### Requirement: Remove an account
The app SHALL let the user remove an account after confirmation. Removal MUST delete its secret, cached catalog, its sync targets and its queued changes, and MUST warn when unsynced changes would be lost. Entries SHALL stay on this computer.

#### Scenario: Remove with pending changes
- **WHEN** the user removes an account that has queued unsynced changes
- **THEN** the confirmation states how many changes will be lost before anything is deleted

#### Scenario: Entries kept after removal
- **WHEN** the user removes a Jibble account
- **THEN** its entries stay in the history with their names, and their Jibble sync status is removed

### Requirement: Catalog refresh
The app SHALL cache the current account's clients, projects and activities locally and refresh them at startup, every hour while running, when the account becomes current, and with the main window's Refresh. Archived items MUST NOT be offered for new entries.

#### Scenario: New project appears
- **WHEN** a project is added in the provider's web app and the catalog refreshes
- **THEN** the project is selectable in the start form

#### Scenario: Refresh while offline
- **WHEN** a catalog refresh fails because the network is unavailable
- **THEN** the previously cached catalog stays usable and the refresh is retried at the next interval

### Requirement: Capabilities drive the UI
Each provider SHALL declare which features it supports (backdated start, running timers, editing, deleting, clients, activities, sync modes). The app MUST hide or disable controls for unsupported features and MUST reject unsupported operations. The activity field SHALL be shown only when the provider supports activities and its cached catalog has an active activity, or the provider requires an activity.

#### Scenario: Provider without activities
- **WHEN** the current provider does not support activities
- **THEN** no activity field is shown in the start and edit forms

#### Scenario: Workspace without activities
- **WHEN** the current provider supports activities but its cached catalog has none that are active, and none is required
- **THEN** no activity field is shown in the start and edit forms, and it appears once a catalog refresh brings activities

### Requirement: Local-only provider
The app SHALL offer a local-only provider that needs no credentials, keeps entries on this computer and lets the user manage clients, projects and activities locally.

#### Scenario: Tracking without an account
- **WHEN** the user chooses the local-only provider
- **THEN** starting, stopping, listing and editing entries work with no network access

### Requirement: Local catalog
While "Local" is selected, Settings SHALL show a "Local catalog" section: a Client drop-down listing the local clients by name ("No client" too when projects have no client), then "Add new…", with a Manage button to its right; below it, under "Projects", the chosen client's projects. There SHALL be no controls for local activities; their data stays.

#### Scenario: Client and its projects
- **WHEN** Local is selected and the local catalog has the clients Acme and Globex, and Acme has the projects Shop and Website
- **THEN** the drop-down shows Acme with Manage to its right, and "Projects" lists Shop and Website

#### Scenario: Not with an account
- **WHEN** an account is current
- **THEN** no "Local catalog" section is shown

### Requirement: Manage a local client
Manage SHALL open a dialog for the chosen client with its name in a text field and Cancel, Delete and Save; "Add new…" SHALL open the same dialog empty, with Cancel and Add, and the added client becomes the chosen one. Delete SHALL ask first, showing how many projects (deleted with the client) and time entries belong to the client. The buttons SHALL follow "Dialog buttons". Time entries SHALL keep the names they were saved with; a name another client has SHALL be refused with a notice.

#### Scenario: Rename
- **WHEN** the user opens Manage for Acme, types "Acme Corp" and presses Enter or Save
- **THEN** the client is renamed and keeps its projects

#### Scenario: Delete asks with counts
- **WHEN** the user presses Delete in Acme's dialog and Acme has 2 projects and 5 time entries
- **THEN** the question shows "Projects: 2" and "Time entries: 5" with Delete and Cancel; Delete removes the client and its projects, and the entries keep their names

#### Scenario: Add a client
- **WHEN** the user picks "Add new…", types "Initech" and presses Add
- **THEN** Initech is added and chosen in the drop-down

### Requirement: Manage local projects
Each listed project's name SHALL be editable in place by a click: Enter saves, Escape or a click elsewhere restores it. A thin bin icon right of each name SHALL delete the project after a question showing how many time entries have it. A field with "Add project" at the end of the list SHALL add a project to the chosen client. Time entries SHALL keep the names they were saved with; a name another project of the client has SHALL be refused with a notice.

#### Scenario: Rename in place
- **WHEN** the user clicks "Website", types "Web" and presses Enter
- **THEN** the project is renamed

#### Scenario: Escape restores
- **WHEN** the user edits a project's name and presses Escape
- **THEN** the old name is shown and nothing is saved

#### Scenario: Delete asks with the entries
- **WHEN** the user clicks the bin icon next to "Shop", which 3 time entries have
- **THEN** the question shows "Time entries: 3" with Delete and Cancel; Delete removes the project, Cancel keeps it

#### Scenario: Add a project
- **WHEN** the user types "Docs" in the last line and presses Enter or "Add project"
- **THEN** Docs is added to the chosen client's projects

### Requirement: First-run onboarding
On the first launch with no account configured, the app SHALL show a welcome dialog with the account selector (see "Account selector"): "Add new…" shows the provider drop-down listing the available providers and connects one; "Local" continues without an account. The dialog SHALL appear only once; it can be skipped, and every step stays available in account settings.

#### Scenario: First launch
- **WHEN** the app starts for the first time with no accounts
- **THEN** the welcome dialog offers the account selector, and "Add new…" shows a provider drop-down listing every available provider (e.g. "Jibble")

#### Scenario: Continue without an account
- **WHEN** the user picks "Local" in the welcome dialog
- **THEN** the app uses the local-only provider and the welcome dialog does not appear on later launches

#### Scenario: Skipped
- **WHEN** the user closes the welcome dialog without choosing
- **THEN** the app uses the local-only provider and the dialog does not appear again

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

### Requirement: Catch-up sync when a provider becomes current
When a provider becomes current (login, added or switched to) and is missing entries, has outdated entries or has pending deletes, the app SHALL ask once "Sync N entries to <provider>?", where N counts all three. Confirming SHALL send them. Details SHALL show the counts and the new entries whose client, project or activity has no same-named match there (ignoring case); they sync without those fields unless excluded. After "Not now", the entries SHALL wait in the status bar (see `entry-sync`).

#### Scenario: Log in with local entries
- **WHEN** 40 entries were tracked in local-only mode and the user logs in to Jibble
- **THEN** the app asks "Sync 40 entries to Jibble?" and confirming sends them

#### Scenario: Switch back after changes elsewhere
- **WHEN** Clockify becomes current after 2 entries were edited, 1 deleted and 3 created while Jibble was current
- **THEN** the app asks "Sync 6 entries to Clockify?"

#### Scenario: Unmatched names
- **WHEN** 3 of the new entries use a project name that Jibble does not have and the user opens Details and excludes them
- **THEN** the other entries are synced and the 3 stay unsynced for Jibble

#### Scenario: Not now
- **WHEN** the user answers Not now to "Sync 40 entries to Jibble?"
- **THEN** nothing is sent, the entries keep their states, the footer shows "40 entries not in Jibble", and clicking it asks the question again

#### Scenario: Nothing to sync
- **WHEN** the provider that becomes current already has every entry up to date
- **THEN** no question is shown and the footer shows no count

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

### Requirement: Catalog colors
The cached catalog SHALL keep each project's and client's color as given by the provider (`#RRGGBB`), and no color when the provider gives none or an unreadable value. Clockify, Toggl and solidtime give project colors; Kimai gives project and customer colors (the user's color, else the one Kimai shows); Jibble and the local provider give none. A catalog refresh SHALL update the colors.

#### Scenario: Project color imported
- **WHEN** the catalog refreshes from Clockify, Toggl, solidtime or Kimai and a project has the color "#8BC34A"
- **THEN** the cached project has that color

#### Scenario: Kimai customer color
- **WHEN** a Kimai customer has a color
- **THEN** the cached client has that color

#### Scenario: No or invalid color
- **WHEN** a provider gives no color, null, or a value that is not `#RRGGBB`
- **THEN** the cached item has no color and the catalog refresh succeeds

#### Scenario: Colors survive a restart
- **WHEN** the app restarts with a cached catalog that has colors
- **THEN** the colors are read back from the local store

### Requirement: Account selector
The welcome dialog and Settings → Accounts SHALL offer one drop-down listing "Local", then the configured accounts, then "Add new…". Choosing an account SHALL make it current; "Add new…" SHALL start the connect flow, and the added account SHALL become current. Settings SHALL show Remove on the selector's line, right of the selector, only for the selected account, never for Local; there SHALL be no Refresh catalog and no "Sync entries…" button.

#### Scenario: Switch account
- **WHEN** the user picks a configured Clockify account in the selector
- **THEN** Clockify becomes current and Remove is shown right of the selector, on its line

#### Scenario: Add new
- **WHEN** the user picks "Add new…" and connects a Toggl account
- **THEN** the Toggl account is saved and becomes current

#### Scenario: Local
- **WHEN** the user picks "Local"
- **THEN** the app is in local-only mode and no Remove is shown
