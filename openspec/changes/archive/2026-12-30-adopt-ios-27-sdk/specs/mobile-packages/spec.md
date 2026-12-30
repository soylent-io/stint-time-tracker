# Spec Delta

## ADDED Requirements

### Requirement: iOS SDK of a release
The iOS app of a release SHALL be built with a fixed, released version of Xcode whose SDK Apple accepts for uploads.

#### Scenario: Release build
- **WHEN** a release tag builds the iOS app
- **THEN** it is built with the Xcode version set in the repository, not with the runner's changing default
