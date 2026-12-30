# Proposal

## Why

Apple is expected to require the iOS 27 SDK for uploads from April 2027. An app built with it fails to launch unless it uses UIKit's scene life cycle. The iced version in use supports scenes, so the reason for staying on Xcode 26 is gone.

## What Changes

- The iOS app declares one scene in its `Info.plist`.
- `mobile/ios/build.sh` no longer refuses release builds with Xcode 27.
- The iOS jobs of CI and of the release workflow use the `xcode-27` runner and Xcode 27.1.
- Nothing changes for users: the same iOS versions (15 or later) and the same behaviour.

## Capabilities

### New Capabilities

_None._

### Modified Capabilities

- `mobile-app`: the app starts and returns from the background also when built with the iOS 27 SDK.
- `mobile-packages`: the released iOS app is built with an SDK that Apple accepts for uploads.

## Impact

- `mobile/ios/project.yml`, `mobile/ios/build.sh`, `.github/actions/ios-tools`, `.github/workflows/ci.yml`, `.github/workflows/release.yml`, `docs/mobile.md`, `docs/ci.md`.
- No change to Rust code, iced or winit. `mobile-background` keeps its requirements; they are checked again on the simulator.
