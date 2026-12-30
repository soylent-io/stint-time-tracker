# Design

## Context

Xcode 27 was refused for release builds because winit lacked the scene life cycle. iced v26.12.0-rc2 brings a winit that observes the scene notifications and puts its window in the app's scene when `Info.plist` has a `UIApplicationSceneManifest`. Platform decisions are in `openspec/references/architecture.md`; desktop systems and Android are not affected.

## Goals / Non-Goals

**Goals:**
- An app that is ready for the iOS 27 SDK and behaves as before on iOS 15 and later.

**Non-Goals:**
- Several windows on iPad.
- Changes to iced or winit.

## Decisions

- **Manifest** as iced documents it: one configuration named "Default", no multiple scenes, no storyboard, whose window would cover iced's, and no delegate class, which is not needed.
- **No version check in `build.sh`:** the manifest works with the SDKs of Xcode 26 and 27, so both can build a release.
- **Runner `xcode-27`** for all three iOS jobs, so that the archive is made and uploaded by the same Xcode. It has Apple silicon only, which is enough: the debug build uses the runner's own architecture, and clippy for `x86_64-apple-ios` needs no Intel machine. XcodeGen is not in the image; `ios-tools` installs it, as before.
- **Xcode 27.1**, the image's default, stays pinned by path, so that a new image does not change the SDK of a release. 27.3 is still a release candidate there.
- The desktop jobs stay on `macos-latest`.

## Risks / Trade-offs

- [The build with the iOS 27 SDK cannot be checked before the workflows run; the development Mac has Xcode 26.5] → the manifest is tested with the iOS 26.5 simulator; CI compiles with Xcode 27.1 after the push. CI does not start the app, so `docs/release.md` asks to open the TestFlight build before publishing.
- [Later images drop the simulator runtime of 27.1, then Xcode 27.1 itself; the image keeps three runtimes] → the `ios` jobs fail, in CI before a release tag; raise the version in `ios-tools`.
- [Scenes are new code on iPad and on iOS versions before 26 too; only the iPhone 17 simulator with iOS 26.5 was run] → `docs/mobile.md` says so.
