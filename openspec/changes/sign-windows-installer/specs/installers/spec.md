# Spec Delta

## MODIFIED Requirements

### Requirement: Signing when credentials exist
macOS artifacts SHALL be signed and notarized and Windows artifacts SHALL be code-signed whenever signing credentials are configured. Without credentials, local builds and release-candidate builds SHALL still be produced and marked `-unsigned` in their file name; a final release tag `vX.Y.Z` SHALL instead fail as defined by each platform's final-release signing requirement.

#### Scenario: Signed macOS build
- **WHEN** Apple signing credentials are configured and a release is built
- **THEN** the `.dmg` and `.app` pass `spctl --assess` and are stapled

#### Scenario: No credentials
- **WHEN** signing credentials are missing for a local build or a release-candidate tag `vX.Y.Z-rcN`
- **THEN** unsigned artifacts with `-unsigned` in the file name are produced and the workflow succeeds

#### Scenario: Release candidate with credentials
- **WHEN** signing credentials are configured and a release-candidate tag is pushed
- **THEN** the release candidate's artifacts are signed like a final release and carry no `-unsigned` suffix

## ADDED Requirements

### Requirement: Final Windows releases are signed
For a final release tag `vX.Y.Z`, the release workflow MUST fail the Windows build before compiling when no complete Windows signing credentials are configured, and MUST NOT create a release containing an `-unsigned` Windows artifact.

#### Scenario: Final tag without Windows credentials
- **WHEN** a maintainer pushes `v1.2.0` and the Windows signing credentials are missing or incomplete
- **THEN** the Windows build fails before compiling with a message naming the missing variables (never their values), and no draft release is created

#### Scenario: Release candidate without Windows credentials
- **WHEN** a maintainer pushes `v1.2.0-rc1` and the Windows signing credentials are missing
- **THEN** the Windows build produces an `-unsigned` `.msi` and the draft pre-release is created

### Requirement: Windows signatures verified and timestamped
Every signed Windows release artifact SHALL be verified in the run that produced it: the `.msi` and the `stint.exe` it installs MUST have a valid Authenticode signature chaining to a trusted root, with a SHA-256 digest and an RFC 3161 timestamp, and the signature MUST name the application. A failed check MUST fail the build.

#### Scenario: Valid signature
- **WHEN** a signed `.msi` is built
- **THEN** the verification passes for the `.msi` and for the `stint.exe` extracted from it, and the signer, issuer and timestamp are written to the job summary

#### Scenario: Missing timestamp
- **WHEN** an artifact is signed but carries no timestamp
- **THEN** verification fails and no release is created

#### Scenario: Unsigned artifact name matches content
- **WHEN** an `.msi` named `-unsigned` is verified
- **THEN** verification passes only if the file has no signature

### Requirement: Windows signing credential expiry warning
When the expiry date of the Windows signing client secret is recorded, CI SHALL warn when it expires within 45 days and the release workflow SHALL fail with a rotation hint once it has expired.

#### Scenario: Secret about to expire
- **WHEN** the recorded expiry date is 30 days away and CI runs on `main`
- **THEN** CI shows a warning naming the secret and its expiry date and succeeds

#### Scenario: Secret expired
- **WHEN** the recorded expiry date has passed and a release tag is pushed
- **THEN** the release workflow fails before building with a message to rotate the secret

#### Scenario: No expiry recorded
- **WHEN** no expiry date is recorded
- **THEN** CI shows a notice that the expiry is unknown and continues
