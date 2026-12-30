# Tasks

## 1. App

- [x] 1.1 Add the scene manifest to `mobile/ios/project.yml` with a test in `crates/tt-app/tests/packaging.rs` for its content; verify the built app's `Info.plist`
- [x] 1.2 Check on the iOS 26.5 simulator: full screen, background and return with a running entry, rotation, keyboard, scheduled notification, light/dark switch; note the run in `docs/mobile.md`

## 2. Build and CI

- [ ] 2.1 Remove the Xcode check from `mobile/ios/build.sh`; verify that the unsigned release archive builds with the installed Xcode
- [x] 2.2 Move the iOS jobs to `xcode-27` and `ios-tools` to Xcode 27.1; verify with `actionlint` (the jobs themselves run after the push)
- [x] 2.3 Update `docs/mobile.md` and `docs/ci.md`
