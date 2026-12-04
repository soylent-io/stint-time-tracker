## ADDED Requirements

### Requirement: Local catalog
While "Local" is selected, Settings SHALL show a "Local catalog" section: a Client drop-down listing the local clients by name ("No client" too when projects have no client), then "Add new…", with a Manage button to its right; below it, under "Projects", the chosen client's projects. There SHALL be no controls for local activities; their data stays.

#### Scenario: Client and its projects
- **WHEN** Local is selected and the local catalog has the clients Acme and Globex, and Acme has the projects Shop and Website
- **THEN** the drop-down shows Acme with Manage to its right, and "Projects" lists Shop and Website

#### Scenario: Not with an account
- **WHEN** an account is current
- **THEN** no "Local catalog" section is shown

### Requirement: Manage a local client
Manage SHALL open a dialog for the chosen client with its name in a text field and Delete, Save and Cancel; "Add new…" SHALL open the same dialog empty, with Add and Cancel, and the added client becomes the chosen one. Delete SHALL ask first, showing how many projects (deleted with the client) and time entries belong to the client. The buttons SHALL follow "Dialog buttons". Time entries SHALL keep the names they were saved with; a name another client has SHALL be refused with a notice.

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

### Requirement: Catalog refresh
The app SHALL cache the current account's clients, projects and activities locally and refresh them at startup, every hour while running, when the account becomes current, and with the main window's Refresh. Archived items MUST NOT be offered for new entries.

#### Scenario: New project appears
- **WHEN** a project is added in the provider's web app and the catalog refreshes
- **THEN** the project is selectable in the start form

#### Scenario: Refresh while offline
- **WHEN** a catalog refresh fails because the network is unavailable
- **THEN** the previously cached catalog stays usable and the refresh is retried at the next interval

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
