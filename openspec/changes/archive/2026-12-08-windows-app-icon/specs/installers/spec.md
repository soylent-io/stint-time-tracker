## MODIFIED Requirements

### Requirement: Windows installer
The project SHALL produce a per-user `.msi` for Windows x64 that installs without administrator rights, adds a Start-menu entry and registers an uninstaller. `stint.exe` SHALL embed the app icon in every packaged size and version info naming the app "Stint - Time Tracker", so shortcuts that point at the exe show the app icon and name. Every app window SHALL show the app icon in its title bar and taskbar button, at the sizes for the window's display scale.

#### Scenario: Install on Windows
- **WHEN** a non-admin user runs the `.msi`
- **THEN** the app is installed under the user's local programs folder and a "Stint - Time Tracker" Start-menu entry launches it

#### Scenario: Upgrade on Windows
- **WHEN** the user runs a newer `.msi` over an installed older version
- **THEN** the older version is replaced and only one entry appears in Installed apps

#### Scenario: Uninstall on Windows
- **WHEN** the user uninstalls the app from Installed apps
- **THEN** program files and the Start-menu entry are removed

#### Scenario: Shortcut to the exe
- **WHEN** a shortcut points at `stint.exe` (a package manager's Start-menu entry, a pinned taskbar item, Explorer)
- **THEN** it shows the app icon, and the file's properties name "Stint - Time Tracker"

#### Scenario: Window icons
- **WHEN** an app window opens, or moves to a display with another scale
- **THEN** its title bar and taskbar button show the app icon at that display's icon sizes
