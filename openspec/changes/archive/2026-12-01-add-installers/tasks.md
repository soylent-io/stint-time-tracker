# Tasks

## 1. Identity and assets

- [x] 1.1 Using the icon master `packaging/icons/stint.svg`, add `scripts/render-icons` producing `.icns`, `.ico` and hicolor PNGs (16–512); verify generated files exist and open in an image viewer
  - Verified locally: `scripts/render-icons` writes `stint.icns` (1024 px), `stint.ico` (16–256 px, PNG entries) and hicolor PNGs 16–512; all open (sips, Preview). Generated files are committed.
- [x] 1.2 Set app id `io.soylent.stint`, full name "Stint - Time Tracking", short name "stint" and version source (workspace version) in `crates/tt-app/Cargo.toml`; verify `cargo metadata` shows them
  - `[package.metadata.app]` (id, name, short-name; version = workspace version). Verified: `cargo metadata` shows them; `tests/packaging.rs` checks them against the code and every packaging file.

## 2. macOS

- [x] 2.1 Add `packaging/macos/Info.plist` template and `scripts/package-macos.sh` assembling the `.app` and `.dmg` (`hdiutil`, Applications link); verify the dmg mounts and the app launches on arm64 and x86_64
  - Verified locally (Intel Mac): x86_64 `.dmg` (3.0 MB) mounts with the Applications link, `Info.plist` is complete, and the app launches from it (background, throwaway profile). arm64 `.dmg` (2.8 MB) builds and its arm64 binary verifies. Open: launch on Apple silicon.
- [x] 2.2 Add signing/notarization path (temp keychain, hardened runtime, `notarytool --wait`, staple) gated on secrets, ad-hoc signing otherwise; verify `spctl --assess` passes for a signed build and the unsigned build runs after right-click → Open; secret names match `dot.env` (`APPLE_*`), pushed with `scripts/push-secrets.sh`
  - Implemented in `scripts/package-macos.sh` (temp keychain, Developer ID identity of `APPLE_TEAM_ID`, hardened runtime, `notarytool --wait` with status check, staple); ad-hoc + `-unsigned` verified locally. Secret names match `dot.env`; `scripts/push-secrets.sh` (now sharing `scripts/lib/dotenv.sh`) dry-run verified. Open (needs Apple credentials): `spctl --assess` on a signed build; manual right-click → Open check of the unsigned build.
- [x] 2.3 Document install and Gatekeeper bypass for unsigned builds in `docs/install.md`; verify steps on a clean macOS user account
  - Open: run the steps on a clean macOS user account.

## 3. Windows

- [x] 3.1 Add `packaging/windows/main.wxs` for `cargo-wix` (WiX v4, per-user scope, stable UpgradeCode, MajorUpgrade, Start-menu shortcut); verify install, upgrade over an older build and uninstall in a Windows VM without admin rights
  - Built with WiX 5 `wix build` instead of cargo-wix (design updated). XML well-formed; identity variables checked by `tests/packaging.rs`. Open (needs Windows): build, install, upgrade, uninstall without admin rights in a VM / CI run.
- [x] 3.2 Add signing step (Azure Trusted Signing, PFX fallback) for exe and msi gated on secrets; verify `Get-AuthenticodeSignature` reports Valid for a signed build; secret names match `dot.env`, pushed to GitHub with `scripts/push-secrets.sh`, and the same variables from the main clone's `.env` enable signing in local release builds
  - `scripts/package-windows.sh`: Artifact Signing (signtool + pinned dlib) or PFX, exe before WiX, then msi; variables from the environment or the main clone's `.env`. Dlib extraction and metadata file verified locally. Open (needs Windows and credentials): `Get-AuthenticodeSignature` Valid.
- [x] 3.3 Document Windows install and SmartScreen note in `docs/install.md`; verify on a clean VM
  - Open: run the steps on a clean Windows VM.

## 4. Linux

- [x] 4.1 Add `packaging/linux/io.soylent.stint.desktop` and AppStream metainfo; verify `desktop-file-validate` and `appstreamcli validate` pass
  - Verified: `desktop-file-validate` and `appstreamcli validate --no-net` pass (Ubuntu 24.04 container).
- [x] 4.2 Configure `[package.metadata.deb]` (assets, `$auto` depends) and build with `cargo-deb`; verify install/remove on Ubuntu LTS in a container and `lintian` has no errors
  - Verified in containers: `scripts/package-linux.sh` builds the `.deb`; install/remove on Ubuntu 24.04 removes binary, desktop entry and icons; lintian has no errors (warnings: no man page, initial upload closes no bugs). Maintainer address from the maintainer; the script generates the Debian changelog. A 24.04 build required glibc 2.39, so release builds use ubuntu-22.04: that `.deb` (libc6 >= 2.35) installed and removed cleanly on Ubuntu 22.04, Debian 12 and Debian 13.
- [x] 4.3 Configure `[package.metadata.generate-rpm]` (assets, explicit requires) and build with `cargo-generate-rpm`; verify install/remove on current Fedora in a container
  - Verified in a container: install/remove of the `.rpm` on Fedora 45, no missing libraries.
- [x] 4.4 Document Linux install commands in `docs/install.md`; verify they run as written
  - Verified: the `apt install ./…deb`, `dnf install ./…rpm` and remove commands ran as written in containers.

## 5. Release workflow

- [x] 5.1 Add `.github/workflows/release.yml` on `v*` tags with `verify-version` job; verify a mismatched test tag fails before building
  - Verified locally: `scripts/check-version-tag.sh` passes for `v26.11.0` and fails for `v26.11.1`; actionlint clean. Open (needs a tag push): the job fails before building.
- [x] 5.2 Add native-runner build matrix producing all artifacts with naming `stint_<version>_<os>_<arch>[-unsigned].<ext>` and a size report against the ~25 MB target (warning only); verify a test tag on a fork produces five artifacts
  - Open (needs a test tag on a fork): five artifacts with the naming scheme and size warnings (local `.dmg`/`.deb`/`.rpm` sizes 2.8–3.4 MB; size report runs in `publish`).
- [x] 5.3 Add `publish` job writing `SHA256SUMS` and creating a draft GitHub Release; verify `sha256sum -c SHA256SUMS` passes on the downloaded assets
  - Open (needs a tag push): draft release with `SHA256SUMS`; the job runs `sha256sum -c` itself.
- [x] 5.4 Document the release procedure (bump version, tag, review draft, publish) and required secrets in `docs/release.md`; verify by doing a `v26.11.0` dry run on a fork
  - Open (needs a fork): `v26.11.0` dry run.
