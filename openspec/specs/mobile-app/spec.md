# mobile-app Specification

## Purpose

Defines Stint as an app on iOS and Android: which system versions it supports, how it starts, and where it keeps its data.

## Requirements

### Requirement: Supported mobile systems
Stint SHALL run on iOS and iPadOS 15 or later and on Android 8.0 (API 26) or later, on arm64 devices, in portrait and landscape.

#### Scenario: iPhone
- **WHEN** the user opens Stint on an iPhone with a supported iOS version
- **THEN** the main screen is shown

#### Scenario: Android phone
- **WHEN** the user opens Stint on an Android phone with a supported version
- **THEN** the main screen is shown

### Requirement: Starting on mobile
On mobile the app SHALL open one full-screen window at launch and SHALL NOT use a tray icon, a login item, a single-instance check or idle detection. A failure to open its files SHALL be shown in the app, as on desktop.

#### Scenario: No desktop integrations
- **WHEN** the app starts on a phone
- **THEN** it logs no failure of the tray, login item, single instance or idle detection

#### Scenario: Return to a running app
- **WHEN** the user leaves the app and opens it again while its process is alive
- **THEN** the app shows the same screen and the same running entry as before

### Requirement: Mobile data location
On mobile the app SHALL keep settings, database and logs inside its own private storage, where other apps cannot read them, and SHALL keep them across app updates.

#### Scenario: Settings persist
- **WHEN** the user changes a setting, the system ends the app, and the user opens it again
- **THEN** the changed setting is in effect

#### Scenario: Entries persist
- **WHEN** an entry runs and the system ends the app
- **THEN** the entry still runs, with the same start time, when the app is opened again

### Requirement: iOS scene life cycle
The iOS app SHALL use the scene life cycle that apps built with the iOS 27 SDK need to launch, with exactly one scene. On supported iOS versions it SHALL start, go to the background and return as described in this specification, whichever supported SDK it was built with.

#### Scenario: Launch
- **WHEN** the user opens an app built with the iOS 27 SDK
- **THEN** the main screen fills the app's window, on a phone the whole screen

#### Scenario: One window on iPad
- **WHEN** the user opens Stint on an iPad where it already runs
- **THEN** the existing window is shown and the system offers no second one
