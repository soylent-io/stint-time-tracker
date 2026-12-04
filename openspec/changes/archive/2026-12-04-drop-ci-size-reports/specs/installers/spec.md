## REMOVED Requirements

### Requirement: Installer size reported against target
**Reason**: The maintainer does not want sizes measured during release builds; the footprint targets are guidance, not requirements.
**Migration**: Measure an installer on demand with `cargo xtask size-report --installer <file>`.
