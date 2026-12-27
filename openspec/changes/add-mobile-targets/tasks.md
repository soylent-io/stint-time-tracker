# Tasks

## 1. Dependencies per target

- [ ] 1.1 Split iced's features by target in `Cargo.toml` and `crates/tt-app/Cargo.toml`; verify `cargo tree -p tt-app -e features -i iced` is unchanged for the macOS, Windows and Linux targets and shows `wgpu` without `vello-cpu`, `x11` and `wayland` for iOS and Android
- [ ] 1.2 Move `auto-launch`, `interprocess` and `open` to desktop target sections and correct the `not(any(macos, windows))` sections of `tt-platform` that mean Linux; verify `cargo deny --locked check` reports nothing new

## 2. Core and platform crates

- [ ] 2.1 Add `Os::Ios`, `Os::Android` and `Os::is_mobile`; decide every exhaustive match (directories, style, status, secret store name); verify unit tests for the mobile directory layouts and store names, and unchanged desktop tests
- [ ] 2.2 Add mobile stubs for login item, single instance, idle source, session events and tray without unreachable-code or unused warnings; verify clippy with `-D warnings` for `x86_64-apple-ios` and `aarch64-linux-android`

## 3. App crate

- [ ] 3.1 Make `tt-app` compile for all five targets, with link opening behind a function in `tt-platform`; verify clippy for all five and a linked debug build for `x86_64-apple-ios` and `aarch64-linux-android`

## 4. CI and docs

- [ ] 4.1 Add the iOS and Android clippy jobs to `ci.yml`; verify with `actionlint` and by running each job's commands locally or on the build host
- [ ] 4.2 Document the targets, tools and commands in `docs/ci.md` and the README, and name the mobile targets in `openspec/config.yaml` and `architecture.md`; verify the documented commands run as written

## 5. Desktop unchanged

- [ ] 5.1 Run fmt, Linux and Windows clippy and `cargo test --workspace --locked`; verify all pass and the desktop app starts on macOS (`STINT_BACKGROUND=1`, throwaway profile)
