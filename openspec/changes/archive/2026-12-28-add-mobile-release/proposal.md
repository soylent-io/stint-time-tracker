# Proposal

## Why

The mobile apps can so far only be run from a developer's machine. Testers and users need signed builds that install and update like other apps.

## What Changes

- App icons for both systems, made from `packaging/icons/stint.svg`.
- A release tag also builds a signed iOS app, uploaded to TestFlight, and a signed Android APK, attached to the GitHub release next to the desktop installers, plus an app bundle for Google Play.
- Without signing credentials the release still succeeds: the Android build is debug-signed and marked as such, and iOS is built but not uploaded.
- One version number for all platforms, with an increasing build number for the stores.
- Privacy information both stores require.
- Public store listings, screenshots and review are done by the maintainer and are not part of this change.

## Capabilities

### New Capabilities

- `mobile-packages`: the iOS and Android packages of a release: identity, versions, signing and where they are published.

### Modified Capabilities

_None._ `installers` keeps covering the desktop packages.

## Impact

- `mobile/ios`, `mobile/android`, `packaging/icons`, `scripts/package-ios.sh`, `scripts/package-android.sh`, `scripts/push-ci-settings.sh`, `dot.env`, `.github/workflows/release.yml`, `docs/release.md`, `docs/install.md`.
- Needs from the maintainer: Apple Developer Program membership with an app record for `io.soylent.stint`, an Android upload key, and a Play Console account if Google Play is used.
- Depends on `add-mobile-touch-layout` and `add-mobile-background`.
