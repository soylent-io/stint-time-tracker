# Tasks

## 1. Build host

- [x] 1.1 Add `.acola` with `output_dirs = ["target"]`; verify a build copies nothing from `target/` back
- [x] 1.2 Toolchains on builder-dev (acola session): Rust targets for Windows and macOS, cargo-xwin, cargo-zigbuild, macOS SDK

## 2. Script

- [x] 2.1 `scripts/dist.sh`: platform selection, one acola run that builds the release binaries and copies them to `dist/target/<triple>/release/`; no installers; shellcheck clean
- [x] 2.2 Verify: `scripts/dist.sh` brings back all four binaries with the right format and architecture, and the local `target/` is unchanged

## 3. Docs

- [x] 3.1 `docs/release.md`: local builds through acola with `scripts/dist.sh`, and packaging a returned binary
