# Design

## Context

Already in place from add-installers (do not re-implement):
- `scripts/package-macos.sh` signs when all six `APPLE_*` variables are set (environment first, then the main clone's `.env`): decodes the `.p12` into a temporary keychain, picks the "Developer ID Application" identity of `APPLE_TEAM_ID`, runs `codesign --force --options runtime --timestamp` on the bundle, `codesign --verify --strict`, builds the `.dmg` with `hdiutil`, signs it, submits it with `xcrun notarytool submit --wait --timeout 30m`, prints the notary log when the status is not `Accepted`, and staples the `.dmg`. Without credentials it signs ad hoc (`codesign -s -`) and adds `-unsigned`.
- `release.yml` passes the six names as secrets to both macOS matrix jobs (arm64 and x86_64, both on `macos-latest`); `push-ci-settings.sh`, `dot.env` and the secrets table in `docs/release.md` list them.

Missing: real credentials, a stapled `.app`, Gatekeeper checks, a release gate, the intermediate certificate and keychain search list that `codesign` needs on a clean runner, a stable public Team ID, certificate expiry handling and setup docs. Windows signing is sign-windows-installer (change 22); Linux packages stay unsigned.

## Goals / Non-Goals

**Goals:**
- A final release cannot ship an unsigned or un-notarized macOS disk image.
- The app opens without a Gatekeeper prompt beyond the standard "downloaded from the internet" confirmation, also offline, both from the disk image and after being copied to Applications.
- Every signed artifact is checked with the same tools Gatekeeper uses, in the run that produced it.
- The Team ID is public and stable, so add-auto-update can require that updates come from the same team.

**Non-Goals:**
- Mac App Store distribution, App Sandbox, a universal binary, `.pkg` installers.
- Signing on the maintainer's machine with an Xcode-managed identity (the `.p12` path covers local builds).

## Decisions

### Notarize and staple the `.app` and the `.dmg`
Stapling only the `.dmg` leaves the `.app` without a ticket once it is copied to Applications; Gatekeeper then needs an online lookup on first launch, and add-auto-update copies the bundle out of the disk image. New order: sign the `.app` → `ditto -c -k --keepParent` to a zip → `notarytool submit --wait` → `stapler staple` the `.app` → build the `.dmg` from the stapled app → sign → submit → staple the `.dmg`. Two submissions per architecture (usually minutes each; the existing 30 min timeout applies to each). The existing status handling becomes a function used for both submissions; on `Accepted`, issues from the notary log (warnings) are printed too. Alternative: staple the app from the disk image's ticket and rebuild the image — needs a second submission for the rebuilt image anyway.

### Hardened runtime, no entitlements
Hardened runtime is already on. The app needs none of the runtime exceptions: no JIT, no unsigned executable memory, no third-party dynamic libraries; the keychain, notifications, tray, idle time, sleep/lock notifications, launch at login and network access work without entitlements outside the App Sandbox. So no entitlements file; verification asserts the signature has no entitlements, so adding one later is a reviewed, deliberate change. Manual check of those features on the first signed build (task 4.3).

### Intermediate certificate and keychain search list
An exported `.p12` often holds only the leaf certificate, and `codesign` builds the chain from the keychain search list. The script imports the Developer ID G2 intermediate (`packaging/macos/DeveloperIDG2CA.cer`, public, from apple.com/certificateauthority, checked against a pinned SHA-256 in the script) into the temporary keychain and adds that keychain to the user search list for the run, restoring the original list in the existing cleanup trap. The original Developer ID intermediate expires on 1 February 2027; a certificate issued under it must be replaced by a G2 one before then (the setup guide only creates G2 certificates).

### Team ID: committed, public
The Team ID is printed in every signature, so it is not a secret. `packaging/macos/team-id` (one line, 10 characters `[A-Z0-9]`, empty until the maintainer enrolls) is the single source: `package-macos.sh` signs with that team's identity and `verify-macos.sh` requires it. `APPLE_TEAM_ID` is removed from `dot.env`, `push-ci-settings.sh` and `release.yml`; if it is still set in the environment or `.env` and differs from the file, the script fails with both values (they are public), so a stale value cannot sign with another team. Signing counts as configured when the five remaining `APPLE_*` secrets are set and the file is not empty. add-auto-update (change 13) can embed the same file at build time as the Team ID an update bundle must carry, which is stronger than comparing with the running app's own signature (that check is skipped for unsigned builds); change 13's design should be updated when it is implemented. Forks and the Lurky sample put their own Team ID in the file.

### Release gate: `--require-signed`
`package-macos.sh --require-signed` fails right after loading the variables, before cargo runs, naming missing variables (never values) or the empty Team ID file. `release.yml` adds it when the tag has no `-` (the expression that already sets `--prerelease`). Release candidates still sign whenever credentials exist. Helpers in `scripts/lib/macos-signing.sh` (`macos_signing_mode` → `developer-id|adhoc`, `macos_require_signed`, `macos_team_id`, `macos_cert_expiry_status`) are pure and tested from `cargo test` on Unix runners.

### Verification: `scripts/verify-macos.sh DMG [--require-signed]`
Runs locally and as a release step after packaging, for each architecture:
1. Name rules: `-unsigned` with `--require-signed` fails; a `-unsigned` image must contain an ad-hoc signed app (`codesign -dv` shows `Signature=adhoc`), so names never lie.
2. Signed: `codesign --verify --strict` on the `.dmg`; mount read-only (`hdiutil attach -nobrowse -readonly`, detached in a trap); on the `.app`: `codesign --verify --deep --strict --verbose=2`; `codesign -dv --verbose=4` shows `TeamIdentifier=` equal to `packaging/macos/team-id`, the `runtime` flag and a `Timestamp=`; `codesign -d --entitlements -` is empty; `spctl -a -t exec -vv` on the `.app` and `spctl -a -t open --context context:primary-signature -vv` on the `.dmg` both report `source=Notarized Developer ID`; `xcrun stapler validate` passes for both.
3. Writes authority chain, Team ID, timestamp and notarization source to `$GITHUB_STEP_SUMMARY` (stdout locally).
Matching on `source=Notarized Developer ID` rather than the exit code keeps the check meaningful if Gatekeeper assessments were disabled on a runner.

### Certificate expiry
Developer ID Application certificates last 5 years; signatures made before expiry stay valid because they are timestamped. When signing, the script reads the identity certificate from the temporary keychain and uses `openssl x509 -checkend`: `::warning` within 60 days, failure once expired, both with the rotation hint. The `.p12` is only available to release runs (not to CI on pull requests), so this check runs at release and local signing time; the guide also asks for a calendar reminder. The App Store Connect team key does not expire (it can be revoked); the program membership renews yearly — if it lapses, shipped apps keep working but nothing new can be signed or notarized.

Rotation (documented): Account Holder creates a new G2 Developer ID Application certificate, export `.p12`, update `.env`, `scripts/push-ci-settings.sh`, tag an rc. Do not revoke the old certificate unless its key is compromised: revocation can make Gatekeeper reject already distributed builds.

### Settings
| Name | Kind |
|---|---|
| `APPLE_CERTIFICATE_P12` (base64, one line), `APPLE_CERTIFICATE_PASSWORD`, `APPLE_API_KEY_P8` (base64, one line) | secret |
| `APPLE_API_KEY_ID`, `APPLE_API_ISSUER` | secret (identifiers, kept as secrets; see Open Questions) |
| `APPLE_TEAM_ID` | removed; `packaging/macos/team-id` |

### Platform differences
macOS only; the two architectures are signed, notarized and verified separately on the arm64 runner (`spctl` and `stapler` assess the x86_64 bundle without running it). Windows: sign-windows-installer, which also narrows the general "Signing when credentials exist" requirement; this change only adds macOS requirements so the two never modify the same requirement. Linux: unchanged.

## Risks / Trade-offs

- [D-U-N-S number or enrollment review takes weeks] → rc tags keep shipping unsigned; final tags are blocked by design.
- [Notarization slow or rejected] → per-submission 30 min timeout and the notary log in the job output; the draft is only created when every build succeeds.
- [Two submissions double the macOS release time] → accepted; both architectures run in parallel jobs.
- [Hardened runtime breaks a feature only at runtime] → manual feature check on the first signed rc (task 4.3); an entitlement, if ever needed, is added deliberately with the verification updated.
- [Self-check depends on Apple's tools' output format] → the checks match stable keys (`TeamIdentifier=`, `Timestamp=`, `source=`); a format change fails loudly, not silently.
- [Leaked `.p12` or `.p8`] → revoke the API key in App Store Connect; for the certificate, contact Apple / revoke (accepting the risk above) and rotate.

## Open Questions

- Enroll as an organization (needs a D-U-N-S number and a legal entity; the organization name shows as the developer) or as an individual (personal name shows)?
- Keep `APPLE_API_KEY_ID`/`APPLE_API_ISSUER` as secrets, or make them repository variables?
- Should add-auto-update (change 13) embed `packaging/macos/team-id` as described here instead of comparing with the running app's signature?
