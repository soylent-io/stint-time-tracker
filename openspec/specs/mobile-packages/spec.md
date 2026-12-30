# mobile-packages Specification

## Purpose

Defines the iOS and Android packages built for a Stint release: their identity, version numbers, signing and where users get them.

## Requirements

### Requirement: Mobile app identity
Both mobile apps SHALL use the id `io.soylent.stint`, show the name "Stint" and use Stint's icon in the forms each system expects, including Android's adaptive and monochrome icons.

#### Scenario: Home screen
- **WHEN** the app is installed
- **THEN** the home screen shows Stint's icon and the name "Stint"

### Requirement: Mobile versions
The mobile apps SHALL carry the release's version. Each later release, release candidates included, SHALL have a higher build number than the ones before it, and a final release a higher one than its candidates.

#### Scenario: Candidate then final
- **WHEN** 26.12.0-rc6 and then 26.12.0 are built
- **THEN** both show version 26.12.0 and the final build installs as an update over the candidate

### Requirement: Mobile release builds
A release tag SHALL build the iOS app and the Android packages together with the desktop installers. With credentials the iOS app SHALL be uploaded to TestFlight and the signed APK attached to the GitHub release. Without credentials the release SHALL still succeed and SHALL NOT present an unsigned or debug-signed package as a signed one.

#### Scenario: With credentials
- **WHEN** a release tag is pushed and all signing credentials exist
- **THEN** the build appears in TestFlight and the draft release contains a signed APK with its checksum

#### Scenario: Without credentials
- **WHEN** a release tag is pushed without mobile signing credentials
- **THEN** the release completes, the APK's file name says it is debug-signed, and the log says that the TestFlight upload was skipped

### Requirement: Updates keep data
Installing a newer release over an older one SHALL keep settings, entries and accounts.

#### Scenario: Update
- **WHEN** the user updates the app while an entry runs
- **THEN** the entry still runs and the account is still connected

### Requirement: iOS SDK of a release
The iOS app of a release SHALL be built with a fixed, released version of Xcode whose SDK Apple accepts for uploads.

#### Scenario: Release build
- **WHEN** a release tag builds the iOS app
- **THEN** it is built with the Xcode version set in the repository, not with the runner's changing default
