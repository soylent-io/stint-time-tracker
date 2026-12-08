# installers Specification

## Purpose

Defines how the application is delivered as native installers on macOS, Windows and Linux, how it identifies itself to each OS, and how release artifacts are produced and signed.

## Requirements

### Requirement: macOS disk image
The project SHALL produce a `.dmg` per macOS architecture (arm64, x86_64) containing the `.app` bundle and a link to `/Applications`, with bundle id `io.soylent.stint`.

#### Scenario: Install on macOS
- **WHEN** the user opens the `.dmg` and drags the app to Applications
- **THEN** the app launches from Applications and shows its main window

#### Scenario: Uninstall on macOS
- **WHEN** the user moves the app from Applications to the Trash
- **THEN** the app is removed; user settings and logs stay in their data directories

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

### Requirement: Linux packages
The project SHALL produce `.deb` and `.rpm` packages for x86_64 that install the binary, a desktop entry and hicolor icons, and declare their runtime library dependencies.

#### Scenario: Install deb
- **WHEN** the user installs the `.deb` with `apt install ./<file>.deb` on a supported Debian/Ubuntu release
- **THEN** dependencies are installed and "Stint - Time Tracker" appears in the application launcher with its icon

#### Scenario: Install rpm
- **WHEN** the user installs the `.rpm` with `dnf install ./<file>.rpm` on a supported Fedora release
- **THEN** dependencies are installed and "Stint - Time Tracker" appears in the application launcher with its icon

#### Scenario: Remove package
- **WHEN** the user removes the package with the package manager
- **THEN** the binary, desktop entry and icons are removed

### Requirement: Signing when credentials exist
macOS artifacts SHALL be signed and notarized and Windows artifacts SHALL be code-signed whenever signing credentials are configured. Without credentials, artifacts SHALL still be produced and marked `-unsigned` in their file name.

#### Scenario: Signed macOS build
- **WHEN** Apple signing credentials are configured and a release is built
- **THEN** the `.dmg` and `.app` pass `spctl --assess` and are stapled

#### Scenario: No credentials
- **WHEN** signing credentials are missing
- **THEN** unsigned artifacts with `-unsigned` in the file name are produced and the workflow succeeds

### Requirement: Tag-driven release
Pushing a tag `v<version>` SHALL build all installers on GitHub-hosted runners and create a draft GitHub Release with every artifact and a `SHA256SUMS` file. The tag version MUST match the application version, which is `X.Y.Z` or, for a release candidate, `X.Y.Z-rcN`. Both macOS installers SHALL be built on Apple Silicon runners; the x86_64 one is cross-compiled, and the build MUST fail unless each `.app` binary has exactly its installer's architecture.

#### Scenario: Release tag
- **WHEN** a maintainer pushes tag `v1.2.0` and the app version is `1.2.0`
- **THEN** a draft release `v1.2.0` contains both `.dmg` files, the `.msi`, the `.deb`, the `.rpm` and `SHA256SUMS`

#### Scenario: Release candidate tag
- **WHEN** a maintainer pushes tag `v1.2.0-rc1` and the app version is `1.2.0-rc1`
- **THEN** a draft release `v1.2.0-rc1` marked pre-release contains the same artifacts named with `1.2.0-rc1`; the macOS bundle and the MSI carry version `1.2.0`, and the `.deb` and `.rpm` carry `1.2.0~rc1`, which sorts before `1.2.0`

#### Scenario: Version mismatch
- **WHEN** the pushed tag does not match the app version
- **THEN** the workflow fails before building and no release is created

#### Scenario: Checksums
- **WHEN** a user downloads an artifact and its `SHA256SUMS`
- **THEN** `sha256sum -c` (or equivalent) verifies the artifact

#### Scenario: x86_64 macOS installer
- **WHEN** the release workflow builds `stint_<version>_macos_x86_64.dmg` on an Apple Silicon runner
- **THEN** the bundled `stint` binary is x86_64 only, and packaging fails if it has any other architecture

### Requirement: Release binaries from a build host
`scripts/dist.sh` SHALL build the release binaries of the selected platforms (Linux, Windows, macOS arm64, macOS x86_64; all by default) on a Linux build host through acola, keep `target/` on the host, and bring back only the binaries, to `dist/target/<triple>/release/`. It SHALL NOT build installers; the `package-*.sh` scripts do, and `package-macos.sh --no-build` SHALL accept a returned binary through `CARGO_TARGET_DIR=dist/target`.

#### Scenario: All platforms
- **WHEN** the maintainer runs `scripts/dist.sh`
- **THEN** `dist/target/` holds the Linux, Windows and both macOS release binaries, each with its platform's format and architecture, and the local `target/` is unchanged

#### Scenario: One platform
- **WHEN** the maintainer runs `scripts/dist.sh windows`
- **THEN** only `dist/target/x86_64-pc-windows-msvc/release/stint.exe` is built and returned
