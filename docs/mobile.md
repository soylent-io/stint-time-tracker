# iOS and Android

In development: the app starts and keeps its data, but there is no phone layout and accounts cannot be connected yet.

| | iOS | Android |
|---|---|---|
| Minimum version | 15 | 8.0 (API 26) |
| Project | `mobile/ios` (XcodeGen spec, no committed `.xcodeproj`) | `mobile/android` (Gradle) |
| Rust code | the `stint` binary | the library `crates/tt-mobile` |
| Files | `Library/Application Support/io.soylent.stint` in the app's container | `files/stint` in the app's internal storage |

Settings, database and log are private to the app. The versions come from the workspace version.

## Navigation

The app has one window. Settings, About and Welcome open as screens over the main screen, with a back button at the top; the main screen offers Settings and About at the bottom.

Android's Back closes the topmost of these: drop-down, dialog or question, editor, Start view, screen. In the welcome screen's connect steps it returns to the choice of account. On the main screen with nothing open it leaves the app; a running entry goes on. While the keyboard is shown, Android uses Back to close it first.

Not on mobile: tray and Quit, start at login, menu bar options, idle detection ("Away from the computer"), a second window.

## iOS

Needs a Mac with Xcode and an iOS simulator runtime, [XcodeGen](https://github.com/yonaskolb/XcodeGen) 2.49 and the iOS targets from the README.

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

On 2026-12-27:

| Check | iOS 26.5 simulator (iPhone 17) | Android 15 emulator (Pixel 6, x86_64) |
|---|---|---|
| Main window renders | yes (wgpu on Metal) | yes (wgpu on Vulkan) |
| Touch and typing | yes | yes |
| Running entry survives Home and reopen | yes | yes |
| Running entry survives a terminated process | yes | yes, also when swiped away |
| Rotation | yes | yes |
| Reopening after the system destroyed the activity | – | yes |
| Light and dark mode at start | yes | yes |
| Light/dark switch while open | yes | after reopening |
| Settings, About, Welcome: open and leave with the back button | yes | yes |
| Back: drop-down, editor, screen, then leaves the app; reopen | – | yes |

No check has run on a phone or tablet.

Known problems, with who fixes them:

| Problem | Owner |
|---|---|
| Android: a light/dark switch while the app is on screen shows only after leaving and reopening it. | iced fork |
| iOS: the keyboard stays open after the form with the focused field closes. Said to be fixed in iced `v26.12.0-rc1`; not checked yet. | iced fork |
| iOS: winit logs a warning on every event-loop turn; the log filter hides winit's warnings. | iced fork |
| Texts say "this computer". | change `add-mobile-touch-layout` |
