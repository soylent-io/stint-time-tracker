# Proposal

## Why

On mobile Stint cannot yet store account secrets, and on Android it cannot make HTTPS requests, so no provider can be connected. Links, the light/dark theme and the clock format also need the mobile system's own interfaces.

## What Changes

- Account secrets in the iOS Keychain and the Android Keystore.
- HTTPS on Android with built-in Mozilla root certificates; iOS keeps using the system's certificate check.
- Provider links open in the browser.
- The `system` theme follows the phone's light/dark setting while the app is open, and times follow its 12/24-hour setting.
- Account secrets are left out of device backups; an account restored without its secret asks for the credentials again.

## Capabilities

### New Capabilities

- `mobile-system-integration`: how Stint uses the phone's certificates, browser, theme, clock format and backup.

### Modified Capabilities

- `provider-accounts`: "Secrets stored only in the OS keychain" names the mobile stores and what happens after a restore without secrets.

## Impact

- `crates/tt-platform` (`keychain`, `clock_format`, `appearance`, new `links`), `crates/tt-core/src/http.rs`, `crates/tt-core/src/secrets.rs`, `crates/tt-app/src/theme.rs`, app projects (entitlements, permissions, backup rules).
- New dependencies: `apple-native-keyring-store` with `protected` (iOS), `android-native-keyring-store`, `webpki-root-certs` and `jni` (Android), `objc2-ui-kit` (iOS).
- Depends on `add-mobile-app-projects`.
