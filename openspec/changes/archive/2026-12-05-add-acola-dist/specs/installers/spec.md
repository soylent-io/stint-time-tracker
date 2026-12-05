## ADDED Requirements

### Requirement: Release binaries from a build host
`scripts/dist.sh` SHALL build the release binaries of the selected platforms (Linux, Windows, macOS arm64, macOS x86_64; all by default) on a Linux build host through acola, keep `target/` on the host, and bring back only the binaries, to `dist/target/<triple>/release/`. It SHALL NOT build installers; the `package-*.sh` scripts do, and `package-macos.sh --no-build` SHALL accept a returned binary through `CARGO_TARGET_DIR=dist/target`.

#### Scenario: All platforms
- **WHEN** the maintainer runs `scripts/dist.sh`
- **THEN** `dist/target/` holds the Linux, Windows and both macOS release binaries, each with its platform's format and architecture, and the local `target/` is unchanged

#### Scenario: One platform
- **WHEN** the maintainer runs `scripts/dist.sh windows`
- **THEN** only `dist/target/x86_64-pc-windows-msvc/release/stint.exe` is built and returned
