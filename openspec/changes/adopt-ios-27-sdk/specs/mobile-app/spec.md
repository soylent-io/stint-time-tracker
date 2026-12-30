# Spec Delta

## ADDED Requirements

### Requirement: iOS scene life cycle
The iOS app SHALL use the scene life cycle that apps built with the iOS 27 SDK need to launch, with exactly one scene. On supported iOS versions it SHALL start, go to the background and return as described in this specification, whichever supported SDK it was built with.

#### Scenario: Launch
- **WHEN** the user opens an app built with the iOS 27 SDK
- **THEN** the main screen fills the app's window, on a phone the whole screen

#### Scenario: One window on iPad
- **WHEN** the user opens Stint on an iPad where it already runs
- **THEN** the existing window is shown and the system offers no second one
