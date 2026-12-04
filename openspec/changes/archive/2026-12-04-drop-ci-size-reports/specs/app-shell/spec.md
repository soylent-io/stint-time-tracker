## MODIFIED Requirements

### Requirement: Footprint targets
The release build's footprint SHALL be measurable on demand with `cargo xtask footprint` against these targets on every supported platform: binary ~20 MB; resident memory (RSS) ~50 MB with no window open and ~100 MB with the main window open, measured 10 s after reaching that state; ~0% CPU when nothing on screen changes. The targets are desired values, not hard limits: a miss is reported as a warning and recorded in `docs/footprint.md`, and never fails a test or build. CI and release builds do not measure the footprint.

#### Scenario: Binary size
- **WHEN** the footprint tool runs against a release binary
- **THEN** it reports the binary size against the ~20 MB target

#### Scenario: Memory with window open
- **WHEN** the main window has been open and untouched for 10 seconds
- **THEN** the footprint tool reports resident memory against the ~100 MB target

#### Scenario: Memory with no window
- **WHEN** the main window has been closed for 10 seconds
- **THEN** the footprint tool reports resident memory against the ~50 MB target

#### Scenario: Idle CPU
- **WHEN** the application runs for 60 seconds with no user input and no changing content on screen
- **THEN** the footprint tool reports average CPU usage against the ~0% target (warning at 0.5% of one core or more)

#### Scenario: Target missed
- **WHEN** a measurement misses its target
- **THEN** the footprint tool prints a warning and still exits with code 0

#### Scenario: CI build
- **WHEN** CI or the release workflow builds the app or its installers
- **THEN** no size or footprint is measured or reported
