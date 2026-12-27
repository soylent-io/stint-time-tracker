# Design

## Context

`KeyringSecrets` takes any `keyring-core` store, so only the platform store differs. `reqwest` verifies certificates with `rustls-platform-verifier`, which on Android needs a Kotlin component and a JNI set-up call before the first request. `open` runs commands (`uiopen`, `xdg-open`) that do not exist on phones. The fork initialises `ndk-context` and gives access to the VM and activity.

## Goals / Non-Goals

**Goals:**
- Every provider works on both systems with no provider code changed.
- No Java or Kotlin for this change.

**Non-Goals:**
- Unlocking secrets with biometrics; sharing secrets between devices.
- Private certificate authorities on Android.

## Decisions

- **iOS secrets:** `apple-native-keyring-store` with `protected`, the only store it offers on iOS. Items are accessible after first unlock and stay on this device. It needs a keychain access group entitlement, also in the simulator.
- **Android secrets:** `android-native-keyring-store` 2 (values encrypted with a Keystore key, kept in SharedPreferences), with the store created from `ndk-context`. Alternative: own JNI code; rejected, more to maintain.
- **Android certificates:** `webpki-root-certs` through `tls_certs_only` in `tt_core::http::client()`, on Android only. The platform verifier would need Kotlin code and a class loader in an app that otherwise has none. The cost: a server with a private CA does not work, as with most Android apps, which ignore user-installed CAs by default.
- **Plain `http://` servers** stay possible with the existing warning. iOS asks for local network access for servers at home: the app project gets a usage text.
- **Links:** `UIApplication.open` on the main thread on iOS, an `ACTION_VIEW` intent on Android, both in `tt_platform::links`, which also wraps `open` on desktop.
- **Theme:** on mobile `os_theme` comes from `iced::system::theme()` and `theme_changes()`; no detection code of our own. Returning `None` is not enough: iced then keeps the last forced mode.
- **Clock format:** the `NSDateFormatter` template on iOS (shared with macOS), `DateFormat.is24HourFormat` on Android; read again on resume.
- **Backup:** Android's backup rules exclude the encrypted preferences, whose key never leaves the device; iOS items are "this device only".
- **Time zone:** `jiff` reads Android's `persist.sys.timezone` and time zone data; this is checked, not coded. On iOS it is checked on the simulator with a zone other than the Mac's.

## Risks / Trade-offs

- [Shipped root certificates age] → updated with dependencies, like any other crate.
- [Unsigned simulator builds may lack the entitlement and fail with a keychain error] → sign ad hoc with the entitlements file; report the store error in the UI as on desktop.
- [`jiff` may not find iOS time zone data] → bundle its database for iOS if the check fails.
- [Two `jni` versions in the APK] → size only.
