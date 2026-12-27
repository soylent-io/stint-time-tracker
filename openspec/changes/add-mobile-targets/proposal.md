# Proposal

## Why

Stint should run on iOS and Android. Nothing mobile can start before the workspace compiles for those targets, and a CI check has to keep it compiling while desktop work goes on.

## What Changes

- The workspace compiles for `aarch64-apple-ios`, `aarch64-apple-ios-sim`, `x86_64-apple-ios`, `aarch64-linux-android` and `x86_64-linux-android`.
- iced's renderer is chosen per target: `vello-cpu` with `x11` and `wayland` on desktop as today, `wgpu` on mobile.
- Desktop-only integrations (tray, login item, single instance, idle source, session events) get mobile stubs that report "not supported"; their crates are not built for mobile.
- `Os` gains `Ios` and `Android`, so mobile no longer counts as Linux.
- CI lints all five targets.
- No change on macOS, Windows or Linux, and no app that starts on a phone yet (that is `add-mobile-app-projects`).

## Capabilities

### New Capabilities

_None._ Build support only (`skip_specs`).

### Modified Capabilities

_None._

## Impact

- `Cargo.toml`, `crates/tt-app/Cargo.toml`, `crates/tt-platform` (manifest, `autostart`, `single_instance`, `idle`, `keychain`), `crates/tt-core` (`os`, `dirs`, `secrets`), `crates/tt-app` (`ui/style.rs`, matches on `Os`), `.github/workflows/ci.yml`, `docs/ci.md`, `deny.toml` if a mobile dependency needs it.
- `openspec/config.yaml` and `openspec/references/architecture.md` name the mobile targets.
