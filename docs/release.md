# Release

`.github/workflows/release.yml` builds every installer for a `v<version>` tag and creates a **draft** GitHub Release. Nothing is public until a maintainer publishes the draft.

## Procedure

1. Set the version in the root `Cargo.toml` (`[workspace.package] version`), run `cargo check` so `Cargo.lock` follows, and merge that to `main`. A version is `X.Y.Z` or, for a release candidate, `X.Y.Z-rcN` (e.g. `26.11.0-rc0`).
2. Tag the merge commit and push the tag (needs push rights):
   ```bash
   git tag v<version> && git push origin v<version>
   ```
3. The workflow runs:
   - `verify-version`: the tag must equal `v` + the app version (`scripts/check-version-tag.sh`), otherwise nothing is built.
   - `build`: GitHub-hosted runners build `stint_<version>_macos_arm64.dmg`, `…_macos_x86_64.dmg`, `…_windows_x86_64.msi`, `…_linux_x86_64.deb` and `…_linux_x86_64.rpm` (`-unsigned` added where signing credentials are missing). Both `.dmg` files are built on Apple Silicon (`macos-latest`), x86_64 cross-compiled; `package-macos.sh` checks the binary's architecture.
   - `publish`: writes `SHA256SUMS`, checks it, and creates the draft release with generated notes. It runs only when every build succeeded.
   - Release candidates: the draft is marked **pre-release**. The macOS bundle and the MSI carry `X.Y.Z` (they accept only numbers), so the final `X.Y.Z` MSI installs over the candidate (and, the other way round, a candidate MSI also installs over the final without a downgrade warning); `.deb` and `.rpm` use `X.Y.Z~rcN`, which sorts before `X.Y.Z`. File names keep `X.Y.Z-rcN`.
4. Open the draft under Releases, check the assets and notes, and click **Publish**.

A failed run leaves no release. Fix the cause, delete the tag (`git push --delete origin v<version>`, `git tag -d v<version>`) and tag again.

Push the tag with git; don't create the release on GitHub's Releases page. A tag made there also starts the workflow, whose last step then fails because the release already exists.

## Signing settings

Signing is optional. Without credentials the workflow still succeeds and produces `-unsigned` artifacts.

Secrets are GitHub Actions secrets; identifiers (*italic*) are repository variables, since they are useless without the secrets. All names come from `dot.env`.

| Platform | Settings (all needed) | Effect |
|---|---|---|
| macOS | `APPLE_CERTIFICATE_P12`, `APPLE_CERTIFICATE_PASSWORD` (empty if the `.p12` has no password), `APPLE_API_KEY_P8`, *`APPLE_TEAM_ID`*, *`APPLE_API_KEY_ID`*, *`APPLE_API_ISSUER`* | Developer ID signature with hardened runtime, notarization, stapled `.dmg` |
| Windows, preferred | `AZURE_CLIENT_SECRET`, *`AZURE_TENANT_ID`*, *`AZURE_CLIENT_ID`*, *`AZURE_TRUSTED_SIGNING_ENDPOINT`*, *`AZURE_TRUSTED_SIGNING_ACCOUNT`*, *`AZURE_CERTIFICATE_PROFILE`* | `stint.exe` and `.msi` signed with Azure Artifact Signing (formerly Trusted Signing) |
| Windows, fallback | `WINDOWS_PFX_BASE64`, `WINDOWS_PFX_PASSWORD` | Same, with a `.pfx` code-signing certificate |

Fill them in the main clone's `.env` (`cp dot.env .env`) and upload with:

```bash
scripts/push-ci-settings.sh
```

Linux packages are not signed.

## Building installers locally

The packaging scripts read the same variables from the environment, or else from the main clone's `.env`, so a local build is signed whenever the credentials are there. Certificate passwords are passed to `security`/`signtool` as arguments, visible to other users of the machine while signing runs: sign only on a machine you don't share. Output goes to `dist/`. Build Linux packages with the script, not plain `cargo deb` (it writes the Debian changelog first).

`scripts/dist.sh` builds the release binaries on the Linux build host `builder-dev` through acola (`~/bin/acola`): all four platforms, or the ones given (`scripts/dist.sh windows macos-arm64`). `.acola` keeps `target/` there, and only the binaries come back, to `dist/target/<triple>/release/`. To package one on a Mac: `CARGO_TARGET_DIR=dist/target scripts/package-macos.sh --target aarch64-apple-darwin --no-build`. Linux packages build on the host and land in `dist/`: `~/bin/acola builder-dev -- sh -c '. ~/.acola/env/profile; scripts/package-linux.sh'`.

| OS | Command | Needs |
|---|---|---|
| macOS | `scripts/package-macos.sh --target aarch64-apple-darwin` (or `x86_64-apple-darwin`) | Xcode command-line tools; `rustup target add` for the other architecture |
| Windows (Git Bash) | `scripts/package-windows.sh --install-wix` (installs the pinned WiX once) | .NET SDK; Windows SDK `signtool` for signing |
| Linux | `scripts/package-linux.sh` | `cargo install --locked cargo-deb@3.8.0 cargo-generate-rpm@0.21.1` (versions as in `release.yml`), `dpkg-dev` |

Icons are generated from `packaging/icons/stint.svg` and committed; after changing the SVG, run `scripts/render-icons` on macOS (needs `rsvg-convert`).
