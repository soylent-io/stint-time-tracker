# Proposal

## Why

A menu-bar app runs for weeks without being reopened, so users rarely notice new versions. Fixes to provider integrations (API changes on Jibble or Clockify) must reach users quickly, and updates must never corrupt a running timer.

## What Changes

- Update check shortly after startup, every 24 hours while running, and on demand ("Check for Updates…" in the macOS app menu, the tray menu and Settings).
- A signed manifest `latest.json` published with each GitHub Release, listing per-platform artifact URLs, sizes and signatures.
- minisign verification of both the manifest and the downloaded artifact; anything unverified is discarded.
- Per-platform install, after the user confirms:
  - macOS: download the `.dmg`, verify it, replace the `.app` bundle and relaunch.
  - Windows: download the `.msi`, verify it, quit and run `msiexec`, which starts the new version.
  - Linux (`.deb`/`.rpm`): offer the release page; the package manager owns installed files.
- Installing never interrupts a running timer: the timer state survives the restart.
- Settings: automatic checks on/off; "Skip this version".
- `release.yml` signs the artifacts and publishes `latest.json`.
- iOS and Android are unchanged: TestFlight and the APK handle their updates.

## Capabilities

### New Capabilities

- `auto-update`: discovering, verifying, offering and installing new application versions on each desktop platform.

### Modified Capabilities

- `tray-menu`: the update item, hidden so far, is shown.
- `app-shell`: the macOS app menu offers "Check for Updates…".
- `installers`: a release carries a signed update manifest.

(`app-settings` gains new keys, but its requirements are unchanged.)

## Impact

- `tt-core`: `update` module (versions, manifest, verification, download). `tt-platform`: install kind and install steps per OS, app menu item. `tt-app`: update state, window, menu items, settings. `xtask`: `update-manifest`.
- `packaging/windows/main.wxs`: records the install folder, relaunch action.
- `.github/workflows/release.yml`: signs and uploads `latest.json`; new secrets `UPDATE_SIGNING_KEY`, `UPDATE_SIGNING_KEY_PASSWORD`.
- Dependencies: `minisign-verify` (app), `minisign` (xtask and tests), `rustix` (macOS; already in the tree).
- Depends on add-installers and add-menu-bar.
