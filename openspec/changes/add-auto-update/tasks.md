# Tasks

## 1. Signing key and manifest

- [x] 1.1 Embed `packaging/update-signing.pub` through `build.rs`: without the file updates are unavailable, an unreadable file fails the build; unit-test that the embedded key, if any, parses, and that fixture signatures of both key types verify
- [x] 1.2 `cargo xtask update-manifest`: find the installers, sign, write and check `latest.json`; unit tests with a throwaway key for names with and without `-unsigned`, a missing installer and a wrong public key
- [x] 1.3 `release.yml`: fail early when the key file is there but the secret is not, sign in `publish`, upload the manifest
- [x] 1.4 `scripts/gen-update-key.sh`: require minisign 2; document key storage, backup and rotation in `docs/release.md`; verify the rotation against test key pairs
- [x] 1.5 Maintainer: generate the real key pair, upload the secrets and commit `packaging/update-signing.pub`
- [x] 1.6 Verify on a real pre-release tag that the draft contains a manifest that verifies for every installer. Done with v26.12.0-rc14: the manifest and all five installers verify.

## 2. Check logic

- [x] 2.1 Versions, manifest, signature verification and fetch; unit tests with wiremock for newer/equal/older version, pre-release, bad manifest signature, missing manifest (404) and HTTP error
- [x] 2.2 Schedule (30 s after start, then 24 h of wall-clock time) and settings `auto_update_check` (default on) and `skipped_version`; unit tests with tokio paused time for the schedule, and for disabled checks and skipping incl. the manual override
- [x] 2.3 Install kind (macOS bundle, Windows MSI, Linux deb/rpm, development build); unit tests with fakes

## 3. Download and verification

- [x] 3.1 Download to `<data dir>/updates/` with temp file, size check and signature verification, deleting on failure; unit tests with wiremock for a good, a truncated, an oversized and a wrongly signed file

## 4. User interaction

- [x] 4.1 "Check for Updates…" in the macOS app menu and the tray menu, notification, update window with Install and restart / Later / Skip this version, progress and errors, mentioning a running entry; `update()` and `iced_test` tests for every state
- [x] 4.2 Automatic-check toggle and "Check for Updates…" in Settings (desktop only); tests for the default, the round-trip and mobile

## 5. Platform install

- [x] 5.1 macOS: mount, copy, check the signature and Team ID, exchange bundles, relaunch, open the dmg when not replaceable; unit tests of the steps with a fake host
- [x] 5.2 macOS: update a throwaway bundle end to end against a local server, with a running entry
- [x] 5.3 Windows: start `msiexec` as the last step of quitting; `InstallDir` and the relaunch action in `packaging/windows/main.wxs`; unit tests of the command line and the order
- [x] 5.4 Linux: offer the release page, never download; unit tests
- [x] 5.5 Unit-test that the running entry survives a store close and reopen with the same start time

## 6. Docs

- [x] 6.1 `docs/updates.md` (behavior per OS, the setting, the Linux path), linked from README; `docs/install.md`, `docs/menu-bar.md` and `docs/troubleshooting.md` updated

## 7. Manual checks between two test releases (maintainer)

- [ ] 7.1 macOS: `/Applications` and `~/Applications`, and as a non-admin user (dmg opens); a running entry keeps its start time
- [ ] 7.2 Windows, without admin rights: the new version replaces the old one and starts; a running entry keeps its start time; a cancelled or failed upgrade leaves the old version installed
- [ ] 7.3 Linux: Ubuntu (deb) and Fedora (rpm) offer the release page
