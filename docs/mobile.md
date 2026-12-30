# iOS and Android

Installing: [Install](install.md). Versions, signing and release builds: [Release](release.md).

| | iOS | Android |
|---|---|---|
| Minimum version | 15 | 8.0 (API 26) |
| Project | `mobile/ios` (XcodeGen spec, no committed `.xcodeproj`) | `mobile/android` (Gradle) |
| Rust code | the `stint` binary | the library `crates/tt-mobile` |
| Files | `Library/Application Support/io.soylent.stint` in the app's container | `files/stint` in the app's internal storage |

Settings, database and log are private to the app. Updates keep them.

## Navigation

The app has one window. Settings, About, Welcome and This month open as screens over the main screen, with a back button at the top; the main screen offers This month and Settings (a gear) at the bottom; About is at the end of Settings.

Android's Back closes the topmost of these: drop-down or calendar, dialog or question, editor, Start view, screen. In the welcome screen's connect steps it returns to the choice of account. On the main screen with nothing open it leaves the app; a running entry goes on. While the keyboard is shown, Android uses Back to close it first.

Not on mobile: tray and Quit, start at login, menu bar options, idle detection ("Away from the computer"), a second window.

## Layout and touch

- **Width**: below 600 px the main screen shows the running entry, its buttons and each history row in lines under each other; wider screens keep the desktop's arrangement. Rows with a label and a control break into two lines where they do not fit.
- **Sizes**: text follows the system's defaults (17 pt on iOS, 16 sp on Android), not the user's text size setting. Every control is at least 44 px wide. Buttons and inputs are 36 px high on iOS and 40 on Android, the values and icons of a history row 30 and 32.
- **History**: the lines of an entry are close together, and a thin line is above each entry.
- **Editing**: a tap on a value opens its editor, with **Save** and **Cancel** below it (names are saved by picking one). A tap elsewhere cancels, as on the desktop; scrolling does not. A tap on a date opens a [calendar](editing.md#picking-a-date), another one the keyboard.
- **Keyboard**: on a low screen (a phone with the keyboard open) only the part with the editor is shown, scrolled so that its buttons are visible too. Turning the device closes the keyboard; the typed text stays.
- **Instead of tooltips**: a tap on a value or icon that cannot be used shows why at the top; a tap on the sync mark shows the sync state.
- **Icons**: circular arrows fetch from the provider (Refresh); in a history row, the single round arrow starts the entry again and the bin deletes it, after a question; the mark before the times is a check mark for a synced entry and a crossed circle for one not synced.

## In the background

- **Tracking** goes on: an entry is stored with its start time, also when the system ends the app. Time away never leads to a question.
- **Changes** not sent yet are sent when you leave the app, if there is a connection and the system leaves the time (iOS grants about 30 seconds); the rest is sent the next time the app is open. While the app is in the background it does not refresh; it does so on return.
- **Pomodoro**: the phases follow the clock, also when the system ends the app. A break that begins in the background neither stops nor records the running entry.
- **Notifications** announce the end of a Pomodoro phase and of a break with a planned length. On leaving, Stint schedules them with the system: the next eight phase ends at most, so after about two hours away with the default lengths there are no more until you open the app. A tap opens the app.
- **Permission** is asked for at the first *Start Pomodoro* or break with a planned length. If refused, everything else works, and Settings → General says that notifications are off; allow them in the system's settings for Stint.
- **Android**: a restart of the phone drops scheduled notifications, and so may battery savers of some vendors. On Android 12 the user can switch off *Alarms & reminders* for Stint; notifications may then come late.

There is no timer on the lock screen and no widget.

## Accounts, connections and backup

- **Secrets** are in the iOS Keychain (readable after the first unlock, on this device only) or, on Android, in a file encrypted with a key held by the Android Keystore.
- **HTTPS**: iOS checks certificates with the system. On Android the app trusts Mozilla's root certificates, shipped with it (`webpki-root-certs`); certificate authorities installed on the phone and private ones do not work.
- **Plain `http://` servers** work, with a warning. iOS asks once for access to the local network.
- **Backup**: phone backups contain settings, entries and the log, not the secrets. After a restore on another phone, accounts need their credentials again; on Android the app replaces a file whose key is missing.
- **From the phone**: light/dark mode while the app is open; 12/24-hour clock at start and on return to the app.

## iOS

Needs a Mac with Xcode 26 or 27 and an iOS simulator runtime, [XcodeGen](https://github.com/yonaskolb/XcodeGen) 2.49 and the iOS targets from the README.

Build and start on a simulator (default iPhone 17; another name or id as argument):

```bash
scripts/run-ios.sh
```

See the screen with `open -a Simulator`, or without a window:

```bash
xcrun simctl io "iPhone 17" screenshot stint.png
```

The app log:

```bash
cat "$(xcrun simctl get_app_container "iPhone 17" io.soylent.stint data)/Library/Application Support/io.soylent.stint/logs/"*.log
```

The first start on a freshly booted simulator can take a minute with a black screen, while Metal compiles its shaders.

On an iPhone: run `mobile/ios/build.sh` once to generate `mobile/ios/Stint.xcodeproj`, open it in Xcode, choose a signing team and run.

The app uses the scene life cycle (`UIApplicationSceneManifest` in `mobile/ios/project.yml`), without which an app built with the iOS 27 SDK does not launch. CI and releases build with Xcode 27.1, pinned in `.github/actions/ios-tools`.

The simulator app is signed ad hoc; `build-rust.sh` puts the entitlements into the binary, where the simulator reads them. Without them the Keychain fails with "A required entitlement isn't present".

## Android

Needs JDK 17 or later, Gradle 9, `cargo install --locked cargo-ndk`, the Android targets from the README, `ANDROID_HOME` with build-tools and platform 35, and `ANDROID_NDK_HOME` with NDK r27 or later. An emulator also needs the SDK packages `emulator` and `system-images;android-35;google_apis;x86_64`.

Build the debug APK (`target/android/app/outputs/apk/debug/app-debug.apk`):

```bash
mobile/android/build.sh
```

Build, then install and start on the connected phone or emulator; without one, a headless emulator is started:

```bash
scripts/run-android.sh
```

The app log:

```bash
adb shell "run-as io.soylent.stint sh -c 'cat files/stint/logs/*.log'"
```

## Checked runs

On 2026-12-27 and 28:

| Check | iOS 26.5 simulator (iPhone 17) | Android 15 emulator (Pixel 6, x86_64) |
|---|---|---|
| Main window renders | yes (wgpu on Metal) | yes (wgpu on Vulkan) |
| Touch and typing | yes | yes |
| Running entry survives Home and reopen | yes | yes |
| Running entry survives a terminated process | yes | yes, also when swiped away |
| Rotation, also on a tablet; typed text is kept | yes | yes, without a tablet |
| Reopening after the system destroyed the activity | – | yes |
| Light and dark mode at start | yes | yes |
| Light/dark switch while open | yes | yes |
| Settings, About, Welcome: open and leave with the back button | yes | yes |
| Account secret still there after a restart | yes, in the Keychain only | yes, with a test server |
| HTTPS works; an untrusted certificate is refused | yes | yes |
| Plain `http://` server on the local network | yes, connection only | yes, with the warning |
| Main screen, history rows and Settings fit; Save and Cancel above the keyboard | yes, also on an iPad (A16) | yes |
| Dates and times typed; server address with its own keyboard | yes | yes |
| Provider link opens the browser; the form is kept on return | yes; the form was not checked | yes |
| Clock format changed in the settings shows on return | yes | yes |
| Start time in a time zone other than the computer's | yes | yes |
| Restore: entries are back, the account needs attention | – | yes (local backup transport) |
| Back: drop-down, editor, screen, then leaves the app; reopen | – | yes |
| Stop, then at once Home: the stop reaches a test server | yes | yes |
| End of a Pomodoro phase: notification in the background; a tap opens the app in the right phase | yes | yes |
| The same after the process was ended, and on Android after leaving with Back | yes; the tap was not checked | yes; the tap was not checked |
| Update from a build with a lower number: running entry and account stay | yes | yes, with the release build |
| Notification with the screen locked | not checked | yes |
| Notifications refused: stated in Settings | yes | yes |

No check has run on a phone or tablet.

On 2026-12-30, with the scene life cycle, built with Xcode 26.5, the iOS checks of launch, Home and reopen, terminated process, rotation, keyboard, light/dark switch and Pomodoro notification were repeated on the iPhone 17 simulator, with the same results; the tap on a notification also works after the process was ended. Not checked with it: iPad, iOS versions before 26, and the app built with the iOS 27 SDK.

Known problems, with who fixes them:

| Problem | Owner |
|---|---|
| iOS: winit logs a warning on every event-loop turn; the log filter hides winit's warnings. | iced fork |
