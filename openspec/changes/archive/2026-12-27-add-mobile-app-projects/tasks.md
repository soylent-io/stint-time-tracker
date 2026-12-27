# Tasks

## 1. Start-up

- [x] 1.1 Split `run()` into shared set-up and a desktop and a mobile starter, and drop the stub `single_instance_mobile.rs`; verify desktop tests pass unchanged and a unit test with a mobile `Os` boots with exactly one `OpenWindow` and no login-item, tray or idle effects
- [x] 1.2 Take the Android data directory from the activity and keep iOS on the sandbox directories; verify unit tests for both layouts
- [x] 1.3 Add `crates/tt-mobile` with `android_main`; verify it links for both Android targets and is an empty library on desktop

## 2. App projects

- [x] 2.1 Add `mobile/ios` (XcodeGen spec, build script, Info.plist values, placeholder icon); verify `xcodebuild` builds the simulator app
- [x] 2.2 Add `mobile/android` (Gradle project, manifest with `configChanges`, build script); verify `assembleDebug` builds an APK with both ABIs on acola-builder-linux
- [x] 2.3 Extend `tests/packaging.rs` to check id, name, version and minimum system versions of both projects; verify the test fails on a changed id

## 3. First run

- [x] 3.1 Add `scripts/run-ios.sh` and run the app on a simulator; verify by screenshot that the main window renders, and that a running local entry survives Home and reopen, and a terminated process
- [x] 3.2 Add `scripts/run-android.sh` and run the app on an emulator; verify the same, plus relaunch after Back (Back does nothing yet, so relaunch was checked after swiping the app away)
- [x] 3.3 Record results and known problems in `docs/mobile.md` and send iced problems to the fork's session; verify every failure listed has an owner

## 4. CI

- [x] 4.1 Build the simulator app and the debug APK in CI and upload the APK as a workflow artifact; verify with `actionlint` and by running the job's commands locally or on the build host
