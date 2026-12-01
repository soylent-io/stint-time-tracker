# Proposal

## Why

A menu-bar app runs for weeks without being reopened, so users rarely notice new versions. Fixes to provider integrations (API changes on Jibble or Clockify) must reach users quickly, and updates must never corrupt a running timer.

## What Changes

- Update check on startup, every 24 hours while running, and on demand ("Check for Updates…" in the app and tray menus).
- A signed manifest `latest.json` published with each GitHub Release, listing per-platform artifact URLs, sizes and signatures.
- Signature verification (Ed25519 / minisign) of both the manifest and the downloaded artifact; anything unverified is discarded.
- Per-platform install:
  - macOS: download the `.dmg`, verify it, replace the `.app` bundle and relaunch.
  - Windows: download the `.msi`, verify it, run `msiexec` and quit.
  - Linux (`.deb`/`.rpm`): notify and open the release page; the package manager owns installed files.
- Installing never interrupts a running timer: the user confirms first and the timer state survives the restart.
- Settings: automatic checks on/off, "Skip this version".
- release.yml extension that generates and signs `latest.json`.

## Capabilities

### New Capabilities

- `auto-update`: discovering, verifying, offering and installing new application versions on each platform.

### Modified Capabilities

None. (`app-settings` gains new keys, but its requirements on storage, defaults and recovery are unchanged.)

## Impact

- `tt-app`: updater module, menu items, notification and dialog.
- `.github/workflows/release.yml` (from add-installers): new step to build and sign `latest.json`; new secret `UPDATE_SIGNING_KEY`.
- Dependencies: `minisign-verify`, `semver`, `reqwest` (already present), `notify-rust`.
- Depends on add-installers (artifacts, release) and add-menu-bar (tray menu item).
