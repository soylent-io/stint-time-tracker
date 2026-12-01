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
| `.msi` | WiX `wix build` (v5.0.2, v4 schema) from `scripts/package-windows.sh` | Mature, per-user install, upgrade codes. cargo-wix 0.3.9 supports only WiX v3; WiX 6+ requires the Open Source Maintenance Fee |
| `.deb` | `cargo-deb` | Reads metadata from Cargo.toml, computes shared-lib deps |
| `.rpm` | `cargo-generate-rpm` | Pure Rust, no rpmbuild needed on Ubuntu runners |

Alternatives:
- `cargo-packager` — one config for dmg/app/nsis/wix/deb/AppImage and pairs with `cargo-packager-updater`, but has no `.rpm` output, so a second tool is needed anyway.
- `cargo-bundle` — covers app/deb/rpm/msi but is less maintained and its msi support is experimental.

### macOS signing and notarization
When `APPLE_CERTIFICATE_P12`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_TEAM_ID`, `APPLE_API_KEY_ID`, `APPLE_API_ISSUER` and `APPLE_API_KEY_P8` are set: import into a temporary keychain, `codesign --options runtime --timestamp` the binary and bundle (hardened runtime, minimal entitlements: none required initially), build the dmg, sign it, `xcrun notarytool submit --wait`, `xcrun stapler staple`. Without secrets: ad-hoc sign (`codesign -s -`) so Apple Silicon runs it, and suffix the artifact `-unsigned`.

### Windows signing
Azure Artifact Signing (formerly Trusted Signing) when `AZURE_*` secrets are set: `signtool` with the `Microsoft.ArtifactSigning.Client` dlib (pinned NuGet version), whose `DefaultAzureCredential` reads `AZURE_TENANT_ID`/`AZURE_CLIENT_ID`/`AZURE_CLIENT_SECRET`; fallback `signtool` with a PFX secret. Both run in `scripts/package-windows.sh`, so CI and local builds sign the same way (instead of `azure/trusted-signing-action`, which only runs in CI). Sign the `.exe` before WiX packs it, then the `.msi`. Without secrets: unsigned, suffixed `-unsigned` (SmartScreen will warn).

### MSI details
Per-user install (`%LOCALAPPDATA%\Programs\Stint`) so no admin rights are needed and add-auto-update can upgrade silently; stable `UpgradeCode`, `MajorUpgrade` element so a newer MSI replaces the old one. Start-menu shortcut; no desktop shortcut.

### Linux packages
Binary at `/usr/bin/stint`, desktop entry at `/usr/share/applications/io.soylent.stint.desktop`, icons under `/usr/share/icons/hicolor/<size>/apps/`, AppStream metainfo at `/usr/share/metainfo/`. Linked deps resolved by `cargo-deb` (`$auto`) and rpm auto-req; the libraries winit loads at runtime are declared explicitly (deb: `libxkbcommon0`, `libxkbcommon-x11-0`, `libwayland-client0`, `libx11-6`, `libxcursor1`, `libxrandr2`, `libxi6`, `libxcb1`; rpm: the Fedora names). No GL, fontconfig or libdbus: the app renders with tiny-skia, finds fonts without fontconfig and uses pure-Rust D-Bus. `scripts/package-linux.sh` writes the Debian changelog (version, maintainer, build date) before `cargo deb`, so nothing is maintained by hand per release. Linux packages are not signed in this change (GPG signing belongs with a package repository).

### Release workflow
`release.yml` on `push: tags: ['v*']`:
1. `verify-version`: tag matches `tt-app` version in Cargo.toml.
2. Matrix build jobs (`macos-latest` for arm64 and, cross-compiled, x86_64; `windows-latest`; `ubuntu-22.04`, whose glibc 2.35 keeps the packages installable on Ubuntu 22.04 and Debian 12 — a 24.04 build requires glibc 2.39) reusing `.github/actions/linux-deps`. Each runs `scripts/package-{macos,windows,linux}.sh`, which also work locally.
3. Each job uploads its artifacts. No build cache: caches saved on a tag are not restored by later tags.
4. `publish`: downloads all artifacts, reports each size against the ~25 MB target with `cargo xtask size-report --installer` (target read from `openspec/config.yaml`; GitHub `::warning` when larger), writes `SHA256SUMS`, creates a **draft** GitHub Release with generated notes; a maintainer publishes it.

Artifact names: `stint_<version>_<os>_<arch>[-unsigned].<ext>`, arch `arm64` or `x86_64`. Linux packages carry no `-unsigned` suffix: they are never signed in this change.

### Identity
App id `io.soylent.stint` (bundle id, MSI product name base, desktop file id). Full name "Stint - Time Tracking" (`CFBundleDisplayName`, `.app` bundle name in Finder, MSI product name, Start-menu entry, `.desktop` `Name`, window title, About dialog); short name "stint" (`CFBundleName`, macOS app menu, tray tooltip prefix, binary). One icon master (`packaging/icons/stint.svg`, already in the repo) rendered to `.icns`, `.ico` and hicolor PNGs by a script.

## Risks / Trade-offs

- [Notarization delays or rejection] → `--wait` with 30 min timeout; release stays draft on failure.
- [Unsigned builds trigger Gatekeeper/SmartScreen warnings] → documented in `docs/install.md` with bypass steps; signing is the fix.
- [`macos-13` runner retirement] → x86_64 is cross-compiled on the arm64 runner (packaging needs no execution).
- [rpm dependency names differ across Fedora/openSUSE] → target Fedora names; document openSUSE as best effort.

## Open Questions

- Who owns the Apple Developer ID and the Windows signing identity (and pays for them)? Deferrable: unsigned builds work in the meantime and the workflow switches to signing as soon as the secrets exist.
