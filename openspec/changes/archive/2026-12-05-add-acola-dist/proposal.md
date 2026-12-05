# Proposal

## Why

The maintainer's Mac ran out of disk space, and builds now run on the Linux build host `builder-dev` through acola. Getting a binary or installer back meant writing a copy step by hand for every build.

## What Changes

- `.acola` keeps `target/` on the build host; only files the build writes elsewhere in the tree come back.
- New `scripts/dist.sh [--host HOST] [linux] [windows] [macos-arm64] [macos-x86_64]` (all four by default). It builds only the release binaries on the host (cargo for Linux, cargo-xwin for Windows, cargo-zigbuild with the host's macOS SDK for macOS) and copies them to `dist/target/<triple>/release/`.
- Installers stay with the existing `package-*.sh` scripts. `package-macos.sh --no-build` with `CARGO_TARGET_DIR=dist/target` packages a returned binary on the Mac. `package-linux.sh` can run on the host through acola; its `dist/` output comes back. The `.msi` needs WiX on Windows and still comes from the release workflow.

## Impact

- `.acola`, `scripts/dist.sh`, `docs/release.md`
- Spec: installers (local dist build through a build host)
