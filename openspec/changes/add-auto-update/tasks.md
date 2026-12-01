# Tasks

## 1. Signing keys and manifest

- [ ] 1.1 Generate the update key pair with `scripts/gen-update-key.sh` (secret outside the repo, uploaded as `UPDATE_SIGNING_KEY`/`UPDATE_SIGNING_KEY_PASSWORD`; public key in `packaging/update-signing.pub`) and embed the public key in `tt-app` via `build.rs`; verify the build fails with a clear error when the public key file is missing; unit-test that the embedded public key parses and verifies a fixture signature
- [ ] 1.2 Extend `release.yml` to sign each artifact with minisign and generate + sign `latest.json`, uploading both to the draft release; verify on a fork tag that `minisign -V` succeeds for every artifact and the manifest
- [ ] 1.3 Document key storage, backup and rotation in `docs/release.md`; verify the rotation steps against a test key pair

## 2. Check logic (tt-app updater module)

- [ ] 2.1 Implement manifest fetch, signature verification and semver comparison (ignore pre-releases); verify unit tests with wiremock for newer/equal/older version, bad manifest signature and HTTP error
- [ ] 2.2 Implement schedule (30 s after start, then 24 h) and settings `auto_update_check` (default on) and `skipped_version`; verify unit tests with tokio paused time for schedule, disabled checks and skip behavior incl. manual override
- [ ] 2.3 Implement install-kind detection (macOS bundle, Windows MSI, Linux deb/rpm, dev build); verify unit tests for path/registry/package-query parsing with fakes

## 3. Download and verification

- [ ] 3.1 Implement download to `<cache_dir>/updates/` with temp file, size check and artifact signature verification, deleting on failure; verify unit tests with wiremock for good file, truncated file and wrong signature

## 4. User interaction

- [ ] 4.1 Add "Check for Updates…" to the app menu and tray menu, a notification for available updates and a dialog with Install and restart / Later / Skip this version, mentioning a running timer; verify `iced_test` tests for dialog states and manual check on each OS
- [ ] 4.2 Add the automatic-check toggle to Settings UI; verify toggling persists across restart; settings unit test for the default and round-trip

## 5. Platform install

- [ ] 5.1 macOS: mount dmg, verify Team ID match when signed, atomic bundle swap, relaunch, fallback to opening the dmg when not writable; verify manual update from a v26.11.0 to v26.11.1 test release in `~/Applications` and `/Applications` as non-admin; unit-test the install plan (paths, swap order, relaunch command, not-writable fallback) as a pure function over a fake filesystem
- [ ] 5.2 Windows: launch `msiexec /i ... /passive /norestart` detached and quit; add MSI relaunch action in `packaging/windows/main.wxs`; verify manual update between two test releases in a VM without admin rights; unit-test the generated `msiexec` command line and the quit-after-launch sequence with a fake process launcher
- [ ] 5.3 Linux: notification with "Open release page" via `open`/`xdg-open`; verify manually on Ubuntu (deb) and Fedora (rpm); unit-test that Linux installs produce a notification with the release-page URL and never download
- [ ] 5.4 Verify end to end that a running timer started before the update is still running with the same start time after restart, on macOS and Windows; unit-test that the running entry survives a store close/reopen with identical start time

## 6. Docs

- [ ] 6.1 Document update behavior per OS, the setting and the Linux manual path in `docs/updates.md`; verify the documented steps match the app's menus
