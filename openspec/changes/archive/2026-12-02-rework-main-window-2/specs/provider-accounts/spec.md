# Spec Delta

## ADDED Requirements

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
The welcome dialog and Settings → Accounts SHALL offer one drop-down listing "Local", then the configured accounts, then "Add new…". Choosing an account SHALL make it current; "Add new…" SHALL start the connect flow, and the added account SHALL become current. Settings SHALL show Refresh catalog and Remove only for the selected account, never for Local, and no "Sync entries…" button.

#### Scenario: Switch account
- **WHEN** the user picks a configured Clockify account in the selector
- **THEN** Clockify becomes current and its Refresh catalog and Remove are shown

#### Scenario: Add new
- **WHEN** the user picks "Add new…" and connects a Toggl account
- **THEN** the Toggl account is saved and becomes current

#### Scenario: Local
- **WHEN** the user picks "Local"
- **THEN** the app is in local-only mode and neither Refresh catalog nor Remove is shown

#### Scenario: Refresh catalog tooltip
- **WHEN** the user hovers Refresh catalog
- **THEN** a tooltip says the catalog also refreshes when the account becomes current, with Refresh and every hour

## MODIFIED Requirements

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
