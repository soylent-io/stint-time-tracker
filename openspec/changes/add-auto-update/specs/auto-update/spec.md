# Spec Delta

## Purpose

Keeps installed copies of the application current by discovering new releases, verifying their authenticity and installing them in a way appropriate to each desktop platform without losing a running timer.

## ADDED Requirements

### Requirement: Automatic update checks
When automatic checks are enabled (default), the application SHALL check for a newer version shortly after startup and then every 24 hours while running.

#### Scenario: Newer version available
- **WHEN** a check finds a published version newer than the running one
- **THEN** the user is notified that an update is available

#### Scenario: No newer version
- **WHEN** a check finds no newer version
- **THEN** nothing is shown to the user

#### Scenario: Network failure
- **WHEN** an automatic check fails due to a network error
- **THEN** the error is logged, nothing is shown, and the next scheduled check runs normally

#### Scenario: No release published
- **WHEN** no published release carries an update manifest (only pre-releases exist)
- **THEN** it counts as "no newer version": an automatic check shows nothing and a manual check reports that the app is up to date

#### Scenario: Pre-release
- **WHEN** the latest manifest names a pre-release version
- **THEN** it is not offered

#### Scenario: Finding an update takes no focus
- **WHEN** an automatic check finds a newer version and a tray icon exists
- **THEN** a notification names the version, the tray's update item reads "Update to <version>…", and no window opens by itself; without a tray icon the update window opens

### Requirement: Disable automatic checks
The application SHALL provide a setting to turn automatic update checks off.

#### Scenario: Checks disabled
- **WHEN** automatic checks are off
- **THEN** the application makes no update requests unless the user checks manually

### Requirement: Manual check
The application SHALL offer a "Check for Updates…" action in the macOS app menu, the tray menu and Settings that reports the result to the user, including "up to date" and errors.

#### Scenario: Manual check up to date
- **WHEN** the user chooses "Check for Updates…" and no newer version exists
- **THEN** the application tells the user it is up to date

#### Scenario: Manual check ignores skipped version
- **WHEN** the user previously skipped version 1.3.0 and checks manually while 1.3.0 is the latest
- **THEN** version 1.3.0 is offered

### Requirement: Skip a version
The user SHALL be able to skip an offered version; automatic checks SHALL NOT offer a skipped version again, but SHALL offer any newer version.

#### Scenario: Skipped version not re-offered
- **WHEN** the user skipped 1.3.0 and an automatic check finds 1.3.0 as latest
- **THEN** no notification is shown

#### Scenario: Newer than skipped
- **WHEN** the user skipped 1.3.0 and an automatic check finds 1.4.0
- **THEN** 1.4.0 is offered

### Requirement: Signature verification
The application SHALL verify the update manifest and every downloaded artifact against the minisign public key built into the application, and MUST discard and not install anything that fails verification.

#### Scenario: Tampered artifact
- **WHEN** a downloaded artifact's signature or size does not match the manifest
- **THEN** the file is deleted, nothing is installed and the user is told the update could not be verified

#### Scenario: Tampered manifest
- **WHEN** the manifest signature is invalid
- **THEN** the manifest is ignored and no update is offered

### Requirement: Install requires confirmation
The application SHALL install an update only after the user confirms. A running time entry MUST NOT be stopped by an update and SHALL still be running after the restart.

#### Scenario: Install later
- **WHEN** the user chooses "Later"
- **THEN** nothing is installed and the update is offered again at the next check

#### Scenario: Closing the window while downloading
- **WHEN** the user closes the update window during the download
- **THEN** the download stops and nothing is installed

#### Scenario: Running timer survives update
- **WHEN** a time entry is running and the user confirms installing an update
- **THEN** after the application restarts the same entry is still running with its original start time

#### Scenario: Away when the update is ready
- **WHEN** idle detection stopped the entry and the user is still away, or has not answered the prompt, when the update is installed
- **THEN** the application restarts only after the entry came back or the prompt was answered

#### Scenario: Quit during the install
- **WHEN** the user quits the application while the update is being installed
- **THEN** the application does not start again by itself

### Requirement: macOS install
On macOS the application SHALL download the verified `.dmg`, replace its own `.app` bundle and relaunch. If its bundle location is not writable or the bundle belongs to another user, it SHALL open the disk image for manual installation instead.

#### Scenario: In-place update
- **WHEN** the user confirms an update and the app bundle location is writable
- **THEN** the new version replaces the old bundle and starts

#### Scenario: Other developer
- **WHEN** the running app is signed with a Team ID and the downloaded app is not validly signed with the same one
- **THEN** nothing is replaced or opened and the user is told the update could not be verified

#### Scenario: Bundle not writable
- **WHEN** the user confirms an update and the bundle location is not writable
- **THEN** the downloaded disk image is opened in Finder

### Requirement: Windows install
On Windows the application SHALL download the verified `.msi`, quit and start the installer; the new version SHALL start after installation. If the installation fails or is cancelled, the old version SHALL start again.

#### Scenario: MSI update
- **WHEN** the user confirms an update on Windows
- **THEN** the installer upgrades the app without administrator rights and the new version starts

#### Scenario: Installation cancelled
- **WHEN** the user cancels the installer
- **THEN** the old version starts again

### Requirement: Linux notification only
For Linux `.deb` and `.rpm` installations the application SHALL notify the user of a new version and offer to open the release page, and MUST NOT download or install packages itself.

#### Scenario: Linux update available
- **WHEN** a newer version is found on a deb or rpm installation
- **THEN** a notification names the new version, and the update window offers to open the release page in the browser

#### Scenario: Package upgraded while running
- **WHEN** the package was upgraded while the application runs and a check is made
- **THEN** no update is offered, and a manual check asks the user to restart the application

### Requirement: Development builds
Builds not installed from a release artifact, or built without an update key, SHALL NOT offer or install updates.

#### Scenario: Dev build manual check
- **WHEN** the user runs a development build and chooses "Check for Updates…"
- **THEN** the application reports that updates are unavailable for development builds

### Requirement: Mobile apps have no updater
The iOS and Android apps SHALL NOT check for, offer or install updates and SHALL NOT show update settings.

#### Scenario: Settings on a phone
- **WHEN** the user opens Settings on iOS or Android
- **THEN** there is no update setting or "Check for Updates…"
