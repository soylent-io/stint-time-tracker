## MODIFIED Requirements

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
