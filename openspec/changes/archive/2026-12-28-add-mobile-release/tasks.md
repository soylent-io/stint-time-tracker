# Tasks

## 1. Identity

- [x] 1.1 Render and commit the iOS and Android icons; verify `tests/packaging.rs` checks that all sizes exist and the iOS icon has no transparency
- [x] 1.2 Derive the version and build number for both projects from the workspace version; verify table-driven tests for candidates, finals, patches and out-of-range numbers

## 2. Packages

- [x] 2.1 Add `scripts/package-android.sh` (APK and app bundle, signed or marked as debug-signed); verify with a throwaway key that `apksigner verify` passes and that the file name marks a debug-signed build
- [x] 2.2 Add `scripts/package-ios.sh` (archive, export, upload when credentials exist) and the privacy manifest; verify an unsigned archive builds locally, the entitlements survive the ad hoc signature, and `--upload` without credentials fails with their names (the upload itself waits for the maintainer's app record, `docs/release.md`)
- [x] 2.3 Check that an update keeps data; verify on simulator and emulator by installing a newer build over one with a running entry and an account

## 3. Release workflow

- [x] 3.1 Add the mobile jobs to `release.yml`, with new names in `dot.env` and `push-ci-settings.sh`; verify with `actionlint` and by running the scripts without credentials (the workflow itself runs with the first release tag)

## 4. Docs

- [x] 4.1 Document credentials, key backup and the TestFlight and Android steps in `docs/release.md`, and installing on phones in `docs/install.md`; verify the commands by running them with a throwaway key
