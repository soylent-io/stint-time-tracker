# Design

## Context

A probe on 2026-12-27 (scratch copy, iced tag `v26.12.0-rc0`) built and linked `tt-app` for `x86_64-apple-ios` on the Mac and for `aarch64-linux-android` on acola-builder-linux with the NDK. Only two things stood in the way: `auto-launch` has no mobile implementation (three compile errors), and iced needs `wgpu` instead of `vello-cpu`. Bundled SQLite and `ring` built with the Xcode SDK and the NDK as they are. Nothing was run.

## Goals / Non-Goals

**Goals:**
- One workspace, no fork of `tt-app` for mobile.
- Desktop dependency features stay exactly as they are.

**Non-Goals:**
- Starting the app on a device, app projects, any mobile UI.
- Working mobile secrets, links or notifications: stubs only.

## Decisions

- **Features per target.** The workspace `iced` dependency keeps the shared features (`tokio`, `canvas`, `advanced`, `crisp`). `tt-app` adds `vello-cpu`, `x11` and `wayland` under `cfg(not(any(target_os = "android", target_os = "ios")))` and `wgpu` under the opposite condition. Resolver 3 keeps target features apart. Alternative: a Cargo feature `mobile`; rejected because every build command would have to pass it.
- **`Os::Ios` and `Os::Android` with `Os::is_mobile()`.** Runtime decisions stay testable on desktop, as they are for the three desktop systems today (`Deps::os`). Exhaustive matches make the compiler list every place that needs a decision.
- **Gate at the dependency, stub at the module.** `auto-launch`, `interprocess` and `open` move to the desktop target section; the modules keep their public types and return "not supported" on mobile, so `tt-app` needs few `cfg`s. `cfg(not(any(macos, windows)))` sections that mean Linux are checked one by one.
- **Mobile directories.** `AppDirs::from_base` lays iOS out like macOS and Android like Linux; where the base directory comes from is decided in `add-mobile-app-projects`.
- **CI:** one job per host: iOS targets on `macos-latest`, Android targets on `ubuntu-latest` with the preinstalled NDK and `cargo-ndk`. Clippy only; tests keep running on desktop. `rust-toolchain.toml` does not list the targets, so desktop developers do not download them.
- **Build host.** Android checks run on acola-builder-linux (SDK, NDK r30, Gradle and `cargo-ndk` are there); iOS checks run on the Mac. The host's shared toolchain lacks the Android Rust targets: until they are added, use a private `RUSTUP_HOME` under `target/`.

## Risks / Trade-offs

- [Two renderers mean text and lines differ slightly between desktop and mobile] → accepted; `vello-cpu` does not exist on mobile.
- [`wgpu` brings new crates into `cargo deny`] → `deny.toml` already checks all features and targets; anything new is reviewed in this change.
- [Desktop features change by accident] → compare `cargo tree -e features --target <desktop>` before and after for all three systems.
