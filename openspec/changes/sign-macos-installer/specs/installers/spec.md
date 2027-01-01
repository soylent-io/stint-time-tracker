# Spec Delta

## ADDED Requirements

### Requirement: Final macOS releases are signed and notarized
For a final release tag `vX.Y.Z`, the release workflow MUST fail each macOS build before compiling when an Apple signing setting, including the Team ID, is missing, and MUST NOT create a release containing an `-unsigned` macOS artifact.

#### Scenario: Final tag without Apple credentials
- **WHEN** a maintainer pushes `v1.2.0` and an Apple signing credential or the Team ID is missing
- **THEN** the macOS builds fail before compiling with a message naming what is missing (never secret values), and no draft release is created

#### Scenario: Release candidate without Apple credentials
- **WHEN** a maintainer pushes `v1.2.0-rc1` and the Apple signing credentials are missing
- **THEN** the macOS builds produce ad-hoc signed `-unsigned` disk images and the draft pre-release is created

### Requirement: App and disk image both notarized and stapled
A signed macOS build SHALL carry a stapled notarization ticket on the `.app` inside the disk image and on the `.dmg` itself, so the app passes Gatekeeper without a network connection, also after it was copied out of the disk image.

#### Scenario: Offline first launch after copying
- **WHEN** a user copies the app from a signed disk image to Applications and opens it for the first time without a network connection
- **THEN** Gatekeeper accepts it as a notarized Developer ID app

### Requirement: macOS signatures verified
Every signed macOS release artifact SHALL be verified in the run that produced it: the `.app` MUST pass a deep strict code-signature check with hardened runtime, a secure timestamp, no entitlements and the configured Team ID; Gatekeeper MUST assess the `.app` and the `.dmg` as notarized Developer ID; both stapled tickets MUST validate. A failed check MUST fail the build.

#### Scenario: Valid signed build
- **WHEN** a signed `.dmg` is built
- **THEN** every check passes and the signing authority, Team ID, timestamp and notarization source are written to the job summary

#### Scenario: Wrong team
- **WHEN** the app is signed by a Team ID other than the configured one
- **THEN** verification fails and no release is created

#### Scenario: Unsigned artifact name matches content
- **WHEN** a `.dmg` named `-unsigned` is verified
- **THEN** verification passes only if the app inside carries an ad-hoc signature

### Requirement: Signing identity of the configured team
macOS signing SHALL use only the Developer ID Application identity of the Team ID in the signing settings, and MUST fail the build before signing when the certificate belongs to another team.

#### Scenario: Certificate of another team
- **WHEN** a signing build runs with a certificate whose Team ID differs from the configured one
- **THEN** the build fails before signing and names the configured Team ID

### Requirement: Developer ID certificate expiry warning
When signing, the build SHALL warn when the Developer ID Application certificate expires within 60 days and SHALL fail with a rotation hint once it has expired.

#### Scenario: Certificate about to expire
- **WHEN** a release is signed with a certificate that expires in 30 days
- **THEN** the build shows a warning with the expiry date and succeeds

#### Scenario: Certificate expired
- **WHEN** a release is built with an expired certificate
- **THEN** the build fails before signing with a message to rotate the certificate
