# Tasks

## 1. Identity and assets

- [ ] 1.1 Using the icon master `packaging/icons/stint.svg`, add `scripts/render-icons` producing `.icns`, `.ico` and hicolor PNGs (16–512); verify generated files exist and open in an image viewer
- [ ] 1.2 Set app id `io.soylent.stint`, full name "Stint - Time Tracking", short name "stint" and version source (workspace version) in `crates/tt-app/Cargo.toml`; verify `cargo metadata` shows them

## 2. macOS

- [ ] 2.1 Add `packaging/macos/Info.plist` template and `scripts/package-macos.sh` assembling the `.app` and `.dmg` (`hdiutil`, Applications link); verify the dmg mounts and the app launches on arm64 and x86_64
- [ ] 2.2 Add signing/notarization path (temp keychain, hardened runtime, `notarytool --wait`, staple) gated on secrets, ad-hoc signing otherwise; verify `spctl --assess` passes for a signed build and the unsigned build runs after right-click → Open; secret names match `dot.env` (`APPLE_*`), pushed with `scripts/push-secrets.sh`
- [ ] 2.3 Document install and Gatekeeper bypass for unsigned builds in `docs/install.md`; verify steps on a clean macOS user account

## 3. Windows

- [ ] 3.1 Add `packaging/windows/main.wxs` for `cargo-wix` (WiX v4, per-user scope, stable UpgradeCode, MajorUpgrade, Start-menu shortcut); verify install, upgrade over an older build and uninstall in a Windows VM without admin rights
- [ ] 3.2 Add signing step (Azure Trusted Signing, PFX fallback) for exe and msi gated on secrets; verify `Get-AuthenticodeSignature` reports Valid for a signed build; secret names match `dot.env`, pushed to GitHub with `scripts/push-secrets.sh`, and the same variables from the main clone's `.env` enable signing in local release builds
- [ ] 3.3 Document Windows install and SmartScreen note in `docs/install.md`; verify on a clean VM

## 4. Linux

- [ ] 4.1 Add `packaging/linux/io.soylent.stint.desktop` and AppStream metainfo; verify `desktop-file-validate` and `appstreamcli validate` pass
- [ ] 4.2 Configure `[package.metadata.deb]` (assets, `$auto` depends) and build with `cargo-deb`; verify install/remove on Ubuntu LTS in a container and `lintian` has no errors
- [ ] 4.3 Configure `[package.metadata.generate-rpm]` (assets, explicit requires) and build with `cargo-generate-rpm`; verify install/remove on current Fedora in a container
- [ ] 4.4 Document Linux install commands in `docs/install.md`; verify they run as written

## 5. Release workflow

- [ ] 5.1 Add `.github/workflows/release.yml` on `v*` tags with `verify-version` job; verify a mismatched test tag fails before building
- [ ] 5.2 Add native-runner build matrix producing all artifacts with naming `stint_<version>_<os>_<arch>[-unsigned].<ext>` and a size report against the ~25 MB target (warning only); verify a test tag on a fork produces five artifacts
- [ ] 5.3 Add `publish` job writing `SHA256SUMS` and creating a draft GitHub Release; verify `sha256sum -c SHA256SUMS` passes on the downloaded assets
- [ ] 5.4 Document the release procedure (bump version, tag, review draft, publish) and required secrets in `docs/release.md`; verify by doing a `v26.11.0` dry run on a fork
