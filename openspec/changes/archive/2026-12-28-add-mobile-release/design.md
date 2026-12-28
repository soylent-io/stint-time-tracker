# Design

## Context

`release.yml` builds the desktop installers from a tag and creates a draft release; scripts in `scripts/` do the work so it can also run locally. Signing credentials are optional there. The macOS signing setup (`sign-macos-installer`) already needs an Apple team and an App Store Connect API key.

## Goals / Non-Goals

**Goals:**
- The same script-first approach and credential handling as on desktop.

**Non-Goals:**
- Store listings, review, F-Droid, enterprise distribution.
- Self-update: the stores and the user install updates.

## Decisions

- **Build number** from the version: `YYMMPPCC`, where `CC` is the candidate number or 99 for a final release (26.12.0-rc6 is 26120006, 26.12.0 is 26120099). It needs no counter and stays below Android's limit. Patch and candidate numbers are limited to 99 and 98, checked in the version script.
- **iOS:** `xcodebuild archive` without a signature, then an export with automatic signing and the App Store Connect API key, which signs with a certificate managed by Apple. Signing the archive would create a development certificate on each CI machine. The key is the one used for notarization, if it has the Admin role.
- **Upload switch:** `APPLE_TESTFLIGHT=1`. The other Apple settings already exist for the macOS packages, and an upload without an app record would fail the release.
- **Order:** the upload is the last job, after the draft release: a draft can be deleted, but TestFlight takes a version only once.
- **Android:** `versionName` is `X.Y.Z`, as on iOS. Libraries are aligned to 16 KB pages, by cargo-ndk or an NDK from r28. Gradle signs with an upload key from CI secrets. The APK has arm64 and x86_64 code; the app bundle is a workflow artifact until Google Play is set up.
- **Icons** are rendered by `scripts/render-icons` and committed, like the desktop ones. The iOS icon has no transparency; Android gets the three layers of an adaptive icon.
- **Privacy:** a privacy manifest that declares no tracking and no collected data, and the standard-encryption declaration, so uploads need no manual answers. It gives reasons for `mach_absolute_time`, `stat` and SQLite's `fstatfs`.
- **Release size:** the Rust release profile already strips and uses LTO; nothing is measured in CI, as on desktop.

## Risks / Trade-offs

- [An APK from GitHub and one from Google Play signed with different keys cannot update each other] → use the same key for both when Play is set up; decided before the first Play upload and written in `docs/release.md`.
- [A lost Android key ends updates] → backup steps in `docs/release.md`.
- [Newer iOS SDKs require the UIScene life cycle] → tracked with the iced fork; Xcode's version is pinned in the workflow.
