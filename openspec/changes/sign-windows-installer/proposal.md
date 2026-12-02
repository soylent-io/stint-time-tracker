# Proposal

## Why

add-installers (change 3) wired Windows signing into `scripts/package-windows.sh`, but it has never run with real credentials, nothing checks the result, and a release without credentials silently ships `-unsigned` artifacts. Before the first final release (`v26.11.0`, after `v26.11.0-rc1` ships unsigned), Windows users need an MSI and `stint.exe` that carry a verified publisher, and the release workflow must refuse to publish a final version that is not signed.

## What Changes

- Maintainer setup of Azure Artifact Signing (formerly Trusted Signing, Basic tier) as the preferred signing identity, with the `.pfx` path kept as fallback; manual steps are written down in `docs/release.md` and marked as maintainer tasks.
- Release policy: a final tag `vX.Y.Z` fails the Windows build before compiling when no complete signing credentials exist; release candidates `vX.Y.Z-rcN` and local builds may still be unsigned.
- Signature verification after signing, locally and in CI: `stint.exe` before WiX packs it, the `.msi`, and the `stint.exe` extracted from the `.msi` (valid chain, SHA-256, RFC 3161 timestamp).
- Signature metadata: description (product name) and URL on every signature.
- Endpoint, account and certificate profile move from GitHub secrets to repository variables (non-secret, readable in logs); the client secret's expiry date is recorded as a variable and checked so an expiring secret warns before it breaks a release.
- A packaging smoke job on pull requests that touch packaging builds the MSI with a throwaway self-signed certificate and runs the same verification, so the signing and verification path is exercised without real credentials.
- Docs: Azure setup and rotation guide in `docs/release.md`; publisher and SmartScreen notes in `docs/install.md`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `installers`: final releases require signed Windows artifacts; Windows signatures are verified and timestamped. The general "Signing when credentials exist" requirement is narrowed so unsigned output is only allowed for release candidates and local builds.

## Impact

- `scripts/package-windows.sh`, new `scripts/lib/windows-signing.sh` (pure helpers), new `scripts/verify-windows.sh`.
- `.github/workflows/release.yml` (`--require-signed` on final tags, verification step, variables instead of secrets), new `.github/workflows/packaging.yml` (smoke job).
- `xtask`: `secret-expiry` command (pure date logic, unit-tested; uses the workspace `jiff`).
- `scripts/push-ci-settings.sh`, `dot.env`, `docs/release.md`, `docs/install.md`.
- Tests: `crates/tt-app/tests/windows_signing_script.rs` runs the bash helpers on Unix runners.
- Cost: Azure Artifact Signing Basic, about $9.99/month, paid by the maintainer. Shared decisions (identity, artifact names, release workflow): `openspec/references/architecture.md` and the add-installers design.
