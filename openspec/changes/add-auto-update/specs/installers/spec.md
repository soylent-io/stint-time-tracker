# Spec Delta

## ADDED Requirements

### Requirement: Signed update manifest
Once the update public key is in the repository, every release SHALL contain `latest.json`, naming the version, the release page and, for each desktop installer, its URL, size and minisign signature, and `latest.json.minisig`, its own signature. Both MUST verify against the public key in the repository before the draft is created.

#### Scenario: Release with a key
- **WHEN** a release is built and the signing secrets are set
- **THEN** the draft contains `latest.json` and `latest.json.minisig`, and the manifest lists both `.dmg` files, the `.msi`, the `.deb` and the `.rpm`

#### Scenario: Missing secret
- **WHEN** the public key is in the repository but the signing secret is not set
- **THEN** the workflow fails before building

#### Scenario: No key yet
- **WHEN** the repository has no update public key
- **THEN** the release is created without a manifest and the workflow prints a warning

### Requirement: Windows installer supports updates
The `.msi` SHALL record its install folder for the current user and, when started by the app's updater, SHALL start the new version after installing.

#### Scenario: Started by the updater
- **WHEN** the updater runs the `.msi` and it finishes
- **THEN** the new version starts

#### Scenario: Started by the user
- **WHEN** the user runs the `.msi`
- **THEN** the app is installed and not started
