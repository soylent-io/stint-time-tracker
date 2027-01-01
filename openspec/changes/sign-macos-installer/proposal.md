# Proposal

## Why

add-installers (change 3) implemented Developer ID signing and notarization in `scripts/package-macos.sh`, and release candidates are signed with real credentials (first checked with `v26.12.0-rc13`). But only the `.dmg` is stapled (the `.app` copied out of it is not), nothing checks the result with Gatekeeper, and a release without credentials silently ships `-unsigned` disk images. Before the first final release, macOS users need an app that opens without Gatekeeper warnings, also offline.

## What Changes

- Maintainer setup of the Apple Developer Program, a Developer ID Application certificate (G2 Sub-CA) and an App Store Connect API team key; manual steps written down in `docs/release.md` and marked as maintainer tasks.
- Release policy: a final tag `vX.Y.Z` fails each macOS build before compiling when signing credentials are incomplete; release candidates and local builds may still be unsigned.
- Notarization and stapling of the `.app` as well as the `.dmg`.
- Signing robustness: the Developer ID G2 intermediate is imported into the temporary keychain, which is added to the keychain search list for the run.
- Verification after packaging, locally and in CI: `codesign --verify --deep --strict`, hardened runtime, timestamp, Team ID, no entitlements, `spctl` (`exec` for the app, `open` for the disk image) reporting a notarized Developer ID, and `xcrun stapler validate` for both.
- The Team ID stays in the repository variable `APPLE_TEAM_ID` (maintainer decision); signing uses only that team's identity and verification requires it.
- Certificate expiry warning (60 days) and failure (expired) when signing, with a rotation guide.
- Docs: Apple setup, renewal and rotation in `docs/release.md`; how users check the signature in `docs/install.md`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `installers`: final releases require signed and notarized macOS artifacts; macOS signatures, notarization tickets and the Team ID are verified. (The general "Signing when credentials exist" requirement is narrowed by sign-windows-installer, change 22.)

## Impact

- `scripts/package-macos.sh`, new `scripts/lib/macos-signing.sh` (helpers without side effects), new `scripts/lib/signing.sh` (checks of the signing variables, moved from `package.sh`), new `scripts/verify-macos.sh`.
- New committed file: `packaging/macos/DeveloperIDG2CA.cer` (public Apple intermediate).
- `.github/workflows/release.yml` (`--require-signed` on final tags, verification step), `docs/release.md`, `docs/install.md`.
- Tests: `crates/tt-app/tests/signing_scripts.rs` runs the bash helpers on Unix runners.
- Cost: Apple Developer Program, $99/year, paid by the maintainer. Shared decisions: `openspec/references/architecture.md` and the add-installers design.
