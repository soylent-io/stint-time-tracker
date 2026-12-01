# Design

## Context

CI exists (add-ci-pipeline) and the app builds on all targets (add-app-foundation). Installer formats per platform are fixed in `openspec/references/architecture.md` (platform matrix). Motivation: see proposal.md.

## Goals / Non-Goals

**Goals:**
- Reproducible installers from a tag, with checksums.
- Signing is optional: missing secrets produce unsigned, clearly labeled artifacts instead of failing.

**Non-Goals:**
- Universal macOS binary (two per-arch dmgs are smaller each).
- Windows ARM64, Linux ARM64, AppImage, Flatpak, Snap, Homebrew/winget/package repositories — candidates for later changes.
- Update manifest (add-auto-update).

## Decisions

### Tooling: one dedicated tool per format
| Format | Tool | Why |
|---|---|---|
| `.app` | `scripts/package-macos.sh` assembling the bundle from `Info.plist` template + binary + `.icns` | Bundle is tiny; full control of plist keys add-menu-bar and add-auto-update need |
| `.dmg` | `hdiutil create -format UDZO` (with `/Applications` symlink) | Built into macOS, no extra dependency |
| `.msi` | `cargo-wix` with WiX v4 | Mature, per-machine or per-user install, upgrade codes |
| `.deb` | `cargo-deb` | Reads metadata from Cargo.toml, computes shared-lib deps |
| `.rpm` | `cargo-generate-rpm` | Pure Rust, no rpmbuild needed on Ubuntu runners |

Alternatives:
- `cargo-packager` — one config for dmg/app/nsis/wix/deb/AppImage and pairs with `cargo-packager-updater`, but has no `.rpm` output, so a second tool is needed anyway.
- `cargo-bundle` — covers app/deb/rpm/msi but is less maintained and its msi support is experimental.

### macOS signing and notarization
When `APPLE_CERTIFICATE_P12`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_TEAM_ID`, `APPLE_API_KEY_ID`, `APPLE_API_ISSUER` and `APPLE_API_KEY_P8` are set: import into a temporary keychain, `codesign --options runtime --timestamp` the binary and bundle (hardened runtime, minimal entitlements: none required initially), build the dmg, sign it, `xcrun notarytool submit --wait`, `xcrun stapler staple`. Without secrets: ad-hoc sign (`codesign -s -`) so Apple Silicon runs it, and suffix the artifact `-unsigned`.

### Windows signing
Azure Trusted Signing (`azure/trusted-signing-action`) when `AZURE_*` secrets are set; fallback `signtool` with a PFX secret. Sign the `.exe` before WiX packs it, then the `.msi`. Without secrets: unsigned, suffixed `-unsigned` (SmartScreen will warn).

### MSI details
Per-user install (`%LOCALAPPDATA%\Programs\Stint`) so no admin rights are needed and add-auto-update can upgrade silently; stable `UpgradeCode`, `MajorUpgrade` element so a newer MSI replaces the old one. Start-menu shortcut; no desktop shortcut.

### Linux packages
Binary at `/usr/bin/stint`, desktop entry at `/usr/share/applications/io.soylent.stint.desktop`, icons under `/usr/share/icons/hicolor/<size>/apps/`, AppStream metainfo at `/usr/share/metainfo/`. Runtime deps resolved by `cargo-deb` (`$auto`) and declared manually for rpm (`fontconfig`, `libxkbcommon`, `dbus-libs`, `mesa-libGL`). Linux packages are not signed in this change (GPG signing belongs with a package repository).

### Release workflow
`release.yml` on `push: tags: ['v*']`:
1. `verify-version`: tag matches `tt-app` version in Cargo.toml.
2. Matrix build jobs on native runners (`macos-latest` arm64, `macos-13` x86_64, `windows-latest`, `ubuntu-latest`) reusing `.github/actions/linux-deps`.
3. Each job reports its artifact size against the ~25 MB target (GitHub `::warning` when larger) and uploads it.
4. `publish`: downloads all artifacts, writes `SHA256SUMS`, creates a **draft** GitHub Release with generated notes; a maintainer publishes it.

Artifact names: `stint_<version>_<os>_<arch>[-unsigned].<ext>`.

### Identity
App id `io.soylent.stint` (bundle id, MSI product name base, desktop file id). Full name "Stint - Time Tracking" (`CFBundleDisplayName`, `.app` bundle name in Finder, MSI product name, Start-menu entry, `.desktop` `Name`, window title, About dialog); short name "stint" (`CFBundleName`, macOS app menu, tray tooltip prefix, binary). One icon master (`packaging/icons/stint.svg`, already in the repo) rendered to `.icns`, `.ico` and hicolor PNGs by a script.

## Risks / Trade-offs

- [Notarization delays or rejection] → `--wait` with 30 min timeout; release stays draft on failure.
- [Unsigned builds trigger Gatekeeper/SmartScreen warnings] → documented in `docs/install.md` with bypass steps; signing is the fix.
- [`macos-13` runner retirement] → cross-compile x86_64 on arm64 runner (packaging needs no execution).
- [rpm dependency names differ across Fedora/openSUSE] → target Fedora names; document openSUSE as best effort.

## Open Questions

- Who owns the Apple Developer ID and the Windows signing identity (and pays for them)? Deferrable: unsigned builds work in the meantime and the workflow switches to signing as soon as the secrets exist.
