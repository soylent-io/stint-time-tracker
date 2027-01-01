# Release

`.github/workflows/release.yml` builds every installer and the mobile apps for a `v<version>` tag, creates a **draft** GitHub Release and uploads the iOS app to TestFlight. Nothing is public until a maintainer publishes the draft (TestFlight builds go to the testers you add in App Store Connect).

## Procedure

1. Set the version in the root `Cargo.toml` (`[workspace.package] version`), run `cargo check` so `Cargo.lock` follows, and merge that to `main`. A version is `X.Y.Z` or, for a release candidate, `X.Y.Z-rcN` (e.g. `26.11.0-rc0`), with limits from [Mobile versions](#mobile-versions).
2. Tag the merge commit and push the tag (needs push rights):
   ```bash
   git tag v<version> && git push origin v<version>
   ```
3. The workflow runs:
   - `verify-version`: the tag must equal `v` + the app version (`scripts/check-version-tag.sh`), and the [update key](#update-signing) must have its secret, otherwise nothing is built.
   - `build`: GitHub-hosted runners build `stint_<version>_macos_arm64.dmg`, `…_macos_x86_64.dmg`, `…_windows_x86_64.msi`, `…_linux_x86_64.deb` and `…_linux_x86_64.rpm` (`-unsigned` added where signing credentials are missing; see [Signing settings](#signing-settings)). Both `.dmg` files are built on Apple Silicon (`macos-latest`), x86_64 cross-compiled; `package-macos.sh` checks the binary's architecture, and `scripts/verify-macos.sh` checks the signatures, notarization and stapled tickets and writes them to the job summary.
   - `android`: builds `stint_<version>_android_universal.apk` (`-debug-signed` added without credentials). The app bundle for Google Play (`.aab`) is the workflow artifact `android-bundle`, not a release asset.
   - `ios`: builds the app, not yet signed.
   - `publish`: signs the desktop installers for the app's updater (`latest.json` and `latest.json.minisig`), writes `SHA256SUMS`, checks it, and creates the draft release with generated notes. It runs only when every build succeeded.
   - `testflight`: signs and uploads the iOS app. Without `APPLE_TESTFLIGHT` it does not run, and the `ios` job says "TestFlight upload skipped".
   - Release candidates: the draft is marked **pre-release**. The macOS bundle and the MSI carry `X.Y.Z` (they accept only numbers), so the final `X.Y.Z` MSI installs over the candidate (and, the other way round, a candidate MSI also installs over the final without a downgrade warning); `.deb` and `.rpm` use `X.Y.Z~rcN`, which sorts before `X.Y.Z`. File names keep `X.Y.Z-rcN`.
4. Open the draft under Releases and check the assets and notes. Start the TestFlight build on a phone: CI builds the iOS app but never starts it. Then click **Publish**. Installed apps find a final release from then on; they ignore pre-releases.

A run that fails before `testflight` leaves no release. Fix the cause, delete the tag (`git push --delete origin v<version>`, `git tag -d v<version>`) and tag again. If only `testflight` failed, re-run that job. TestFlight takes each version only once: after an upload, a change of the code needs a new version.

Push the tag with git; don't create the release on GitHub's Releases page. A tag made there also starts the workflow, whose last step then fails because the release already exists.

## Signing settings

A final tag `vX.Y.Z` needs the macOS settings: without them the macOS builds fail before compiling, and no release is created. Otherwise signing is optional: without credentials the workflow still succeeds and produces `-unsigned` installers and a `-debug-signed` APK. Release candidates are signed whenever the credentials exist.

Secrets are GitHub Actions secrets; identifiers (*italic*) are repository variables, since they are useless without the secrets. All names come from `dot.env`.

| Platform | Settings (all needed) | Effect |
|---|---|---|
| macOS | `APPLE_CERTIFICATE_P12`, `APPLE_CERTIFICATE_PASSWORD` (empty if the `.p12` has no password), `APPLE_API_KEY_P8`, *`APPLE_TEAM_ID`*, *`APPLE_API_KEY_ID`*, *`APPLE_API_ISSUER`* | Developer ID signature with hardened runtime, notarization, tickets stapled to the app and the `.dmg` |
| Windows, preferred | `AZURE_CLIENT_SECRET`, *`AZURE_TENANT_ID`*, *`AZURE_CLIENT_ID`*, *`AZURE_TRUSTED_SIGNING_ENDPOINT`*, *`AZURE_TRUSTED_SIGNING_ACCOUNT`*, *`AZURE_CERTIFICATE_PROFILE`* | `stint.exe` and `.msi` signed with Azure Artifact Signing (formerly Trusted Signing) |
| Windows, fallback | `WINDOWS_PFX_BASE64`, `WINDOWS_PFX_PASSWORD` | Same, with a `.pfx` code-signing certificate |
| iOS | `APPLE_API_KEY_P8`, *`APPLE_TEAM_ID`*, *`APPLE_API_KEY_ID`*, *`APPLE_API_ISSUER`*, *`APPLE_TESTFLIGHT`* (`1`) | Signature with a certificate managed by Apple, upload to TestFlight |
| Android | `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, *`ANDROID_KEY_ALIAS`* | APK and app bundle signed with your key |

Fill them in the main clone's `.env` (`cp dot.env .env`) and upload with:

```bash
scripts/push-ci-settings.sh
```

Linux packages are not signed.

### macOS signing setup

Once, with the Account Holder's Apple account. The names are those of `dot.env`:

1. Enroll in the [Apple Developer Program](https://developer.apple.com/programs/enroll/) ($99 a year). Users see the developer's name: an individual's own name, or the name of an organization, which has to be a legal entity with a D-U-N-S number.
2. [Membership details](https://developer.apple.com/account#MembershipDetailsCard) shows the Team ID: `APPLE_TEAM_ID`. It is public, part of every signature.
3. Keychain Access → Certificate Assistant → Request a Certificate From a Certificate Authority: save the request to disk. Then [Certificates](https://developer.apple.com/account/resources/certificates/list) → **+** → **Developer ID Application**, with the profile type **G2 Sub-CA**; upload the request, download the certificate and open it.
4. In Keychain Access → login → My Certificates, export the certificate with its private key as `.p12`, with a strong password: `APPLE_CERTIFICATE_P12` is `openssl base64 -A -in cert.p12`, `APPLE_CERTIFICATE_PASSWORD` the password.
5. [App Store Connect](https://appstoreconnect.apple.com/access/integrations/api) → Users and Access → Integrations → App Store Connect API → Team Keys: generate a key. Notarization needs the Developer role, the [TestFlight](#testflight) upload the Admin role. The page shows `APPLE_API_ISSUER` and `APPLE_API_KEY_ID`. The `.p8` file can be downloaded only once: `APPLE_API_KEY_P8` is `openssl base64 -A -in AuthKey_XXXX.p8`.
6. Keep the `.p12`, its password and the `.p8` in a password manager, outside this repository.
7. Add calendar reminders for the yearly membership renewal and for 60 days before the certificate expires (Certificates shows the date).

If the membership lapses, released apps keep working, but nothing new can be signed or notarized. The API key does not expire.

**Replacing the certificate.** Signing warns from 60 days before it expires and fails afterwards. Released apps stay valid, since their signatures have a timestamp. Repeat steps 3, 4 and 6, run `scripts/push-ci-settings.sh` and tag a release candidate. Don't revoke the old certificate unless its private key was stolen: macOS may then refuse the apps already released with it. If the API key leaks, revoke it in App Store Connect and create a new one.

To check a downloaded image (on a Mac): `APPLE_TEAM_ID=<Team ID> scripts/verify-macos.sh <file>.dmg`.

### TestFlight

Once, before setting `APPLE_TESTFLIGHT=1`:

1. [Certificates, Identifiers & Profiles](https://developer.apple.com/account/resources/identifiers/list) → register the App ID `io.soylent.stint` (explicit; no extra capabilities).
2. [App Store Connect](https://appstoreconnect.apple.com/apps) → **+** → New App: iOS, bundle ID `io.soylent.stint`, a name that is free in the App Store.
3. Users and Access → Integrations → App Store Connect API: use a key with the **Admin** role, so that it may sign with Apple's managed certificate. A key's role cannot be changed; if the one used for notarization has a lower role, create a new key and use it for both.
4. In the app's TestFlight tab, add an internal testing group with automatic distribution.

After a release, Apple processes the build for some minutes; then the group's testers get it in the TestFlight app. Builds for external testers may need Apple's beta review.

### Android key

Create the key once, on your own computer; `keytool` asks for a password:

```bash
keytool -genkeypair -keystore stint.p12 -storetype PKCS12 -alias stint -keyalg RSA -keysize 4096 -validity 10000 -dname "CN=Stint"
```

Put `openssl base64 -A -in stint.p12`, the password and the alias `stint` into `.env`, and keep `stint.p12` with its password in two safe places outside this repository (a password manager, an offline copy). Phones install an update only if it has the same key: when the key is lost, every user has to uninstall Stint, with its data, to get a newer version.

For Google Play, Google makes its own key for a new app, and then the Play version and the APK cannot update each other. Before the first release to open testing or production, use **Manage Play app signing → Change key** in the Play Console to give it this key. Google Play also has to accept the permission `USE_EXACT_ALARM`, which it allows only for apps such as timers and calendars.

A `-debug-signed` APK has a key made on the build machine. It cannot be updated by another build, so don't give it to users.

## Update signing

Installed desktop apps take an update only if it is signed with the key whose public half, `packaging/update-signing.pub`, was built into them ([Updates](updates.md)). This is separate from the signatures above. Without that file, builds offer no updates and releases get no `latest.json`.

Make the key once, with minisign 2:

```bash
scripts/gen-update-key.sh
```

It asks for a password, keeps the secret key in `~/.config/stint-dev/update-key`, writes `packaging/update-signing.pub` (commit it) and uploads the secrets `UPDATE_SIGNING_KEY` and `UPDATE_SIGNING_KEY_PASSWORD` (not set when the password is empty). Keep the secret key file and its password in two safe places outside this repository (a password manager, an offline copy): when the key is lost, every user has to install the next version by hand.

To check a release by hand: `minisign -V -p packaging/update-signing.pub -m latest.json -x latest.json.minisig` (minisign 2; during a [key change](#update-signing) with `update-signing-old.pub`).

**Changing the key**, while you still have the old one:

1. Move the old key folder away and keep the old public key next to the new one: `git mv packaging/update-signing.pub packaging/update-signing-old.pub`. Run `scripts/gen-update-key.sh --no-upload` and commit both files.
2. Make a final release. Its apps accept both keys, but it is still signed with the old one, the only one installed apps know; the workflow sees this from `update-signing-old.pub`.
3. Delete `update-signing-old.pub` and upload the new key and its password as the secrets (`gh secret set UPDATE_SIGNING_KEY < <key file>`, `gh secret set UPDATE_SIGNING_KEY_PASSWORD`, or `gh secret delete` it when the new password is empty). Later releases are signed with the new key and accept only that one. An app that skipped the release of step 2 has to be updated by hand.

If the key is stolen, whoever has it can sign an update that installed apps accept. Make a new key at once, without step 2, and tell users to install the new version by hand.

### Testing an update between release candidates

Start the older candidate with `STINT_UPDATE_URL` set to the newer one's `latest.json`. It has to be reachable without signing in, so publish the pre-release, or serve its files yourself. On Windows the installer starts the new version, which may then run without `STINT_UPDATE_URL` and a `STINT_PROFILE_DIR` you set.

## Mobile versions

The apps show `X.Y.Z`, also for a candidate. The build number is `YYMMPPCC`, made from the version, with `CC` the candidate number or 99 for the final release: 26.12.0-rc6 is 26120006, 26.12.0 is 26120099. X, Y and Z go up to 99 and N up to 98. So each later release is an update for the ones before it (`scripts/lib/version.sh`).

## Building installers locally

The packaging scripts read the same variables from the environment, or else from the main clone's `.env`, so a local build is signed whenever the credentials are there. Certificate passwords are passed to `security`/`signtool` as arguments, visible to other users of the machine while signing runs: sign only on a machine you don't share. Output goes to `dist/`. Build Linux packages with the script, not plain `cargo deb` (it writes the Debian changelog first).

`scripts/dist.sh` builds the release binaries on the Linux build host `builder-dev` through acola (`~/bin/acola`): all four platforms, or the ones given (`scripts/dist.sh windows macos-arm64`). `.acola` keeps `target/` there, and only the binaries come back, to `dist/target/<triple>/release/`. To package one on a Mac: `CARGO_TARGET_DIR=dist/target scripts/package-macos.sh --target aarch64-apple-darwin --no-build`. Linux packages build on the host and land in `dist/`: `~/bin/acola builder-dev -- sh -c '. ~/.acola/env/profile; scripts/package-linux.sh'`.

| OS | Command | Needs |
|---|---|---|
| macOS | `scripts/package-macos.sh --target aarch64-apple-darwin` (or `x86_64-apple-darwin`) | Xcode command-line tools; `rustup target add` for the other architecture |
| Windows (Git Bash) | `scripts/package-windows.sh --install-wix` (installs the pinned WiX once) | .NET SDK; Windows SDK `signtool` for signing |
| Android | `scripts/package-android.sh` | the tools in `docs/mobile.md` |
| iOS | `scripts/package-ios.sh` (unsigned archive), then `scripts/package-ios.sh --upload` to send it to TestFlight | the tools in `docs/mobile.md` |
| Linux | `scripts/package-linux.sh` | `cargo install --locked cargo-deb@3.8.0 cargo-generate-rpm@0.21.1` (versions as in `release.yml`), `dpkg-dev` |

Icons, also those of the mobile apps, are generated from `packaging/icons/stint.svg` and committed; after changing the SVG, run `scripts/render-icons` on macOS (needs `rsvg-convert`).
