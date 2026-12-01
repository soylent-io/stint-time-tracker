# Proposal

## Why

Users install desktop apps through their platform's native installer, not by copying a binary. Building `.dmg`, `.msi`, `.deb` and `.rpm` early, from a tag-driven workflow, de-risks signing and notarization long before the first public release and gives add-auto-update something to update from.

## What Changes

- Packaging metadata under `packaging/`: icons in all required sizes, macOS `Info.plist`, WiX source, Linux `.desktop` file and AppStream metadata, deb/rpm metadata in `crates/tt-app/Cargo.toml`.
- Per-platform artifacts:
  - macOS: `.app` bundle in a `.dmg`, one per architecture (arm64, x86_64), signed and notarized when secrets are configured.
  - Windows: `.msi` (x64), signed when secrets are configured.
  - Linux: `.deb` and `.rpm` (x86_64).
- `.github/workflows/release.yml` triggered by `v*` tags: builds all artifacts on native runners, writes `SHA256SUMS`, creates a GitHub Release (draft until all jobs pass).
- Installer size reported against the ~25 MB target in the release workflow (warning, not a failure).

## Capabilities

### New Capabilities

- `installers`: how the app is packaged, installed, launched and uninstalled on each platform, its identity (bundle id, Start-menu entry, desktop entry, icon) and signing behavior.

### Modified Capabilities

None.

## Impact

- New files: `packaging/**`, `.github/workflows/release.yml`, `scripts/package-{macos,windows,linux}.sh`, `scripts/check-version-tag.sh`, `scripts/render-icons`, `docs/install.md`, `docs/release.md`.
- Build tools in CI: WiX v5 (`wix` .NET tool), `signtool`, `cargo-deb`, `cargo-generate-rpm`, Xcode command-line tools (`codesign`, `notarytool`, `hdiutil`).
- Repository secrets (optional): Apple Developer ID certificate + notarization credentials, Windows code-signing credentials.
- Menu-bar-only mode (`LSUIElement`) is not set here; add-menu-bar owns it.
