# Design

## Context

Already in place from add-installers (do not re-implement):
- `scripts/package-windows.sh` selects Artifact Signing when all six `AZURE_*` variables are set (signtool + pinned `Microsoft.ArtifactSigning.Client` dlib 1.0.151, metadata JSON, timestamp `http://timestamp.acs.microsoft.com`), else `.pfx` when `WINDOWS_PFX_BASE64`/`WINDOWS_PFX_PASSWORD` are set (timestamp DigiCert), else unsigned with `-unsigned`. It signs `stint.exe` before WiX packs it and then the `.msi`, with `-fd SHA256 -td SHA256`.
- Variables come from the environment or the main clone's `.env` (`signing_load`, `signing_complete` in `scripts/lib/package.sh`, which warns by name when a set is incomplete).
- `release.yml` passes all eight names as GitHub secrets; `scripts/push-ci-settings.sh` pushes them as secrets; `dot.env` lists them; `docs/release.md` has a secrets table.

Missing: real credentials, any check that a signature is valid and timestamped, a release gate, expiry handling for the Entra client secret, and setup docs. Nothing in this change runs on macOS or Linux: macOS signing is sign-macos-installer (change 23); Linux packages stay unsigned (add-installers).

## Goals / Non-Goals

**Goals:**
- A final release cannot ship an unsigned Windows installer.
- Every signed artifact is checked (chain, timestamp) in the same run that produced it.
- The signing and verification code path runs on pull requests without real credentials.
- Credential expiry is announced before it breaks a release.

**Non-Goals:**
- EV certificates, hardware tokens, cloud HSM signing services other than Artifact Signing.
- Signing Linux packages, MSIX/Store submission, winget manifests.
- OIDC federated credentials instead of the client secret (see Open Questions).

## Decisions

### Artifact Signing preferred, `.pfx` kept as fallback
Artifact Signing (Basic, about $9.99/month, 5,000 signatures/month) issues short-lived certificates from a Microsoft-managed HSM to an identity Microsoft validated; there is no key file to protect, only an Entra app credential. Eligibility: organizations in the US, Canada, EU, UK, Australia, New Zealand, Japan, South Korea, Singapore, Switzerland, Norway and Israel; individuals only in the US and Canada; validation takes 1–30 business days.

The `.pfx` path stays: it is the fallback when Artifact Signing is not available to the maintainer, and the smoke job uses it with a throwaway certificate. Caveat recorded in `docs/release.md`: since June 2023 publicly trusted OV/EV code-signing keys must live on certified hardware, so a newly bought OV certificate usually cannot be exported to a `.pfx`; the fallback works only with an existing exportable certificate. Alternative considered: a cloud-HSM vendor (e.g. a CA's remote signing service) — rejected for now, each needs its own client tool.

### Release gate: `--require-signed`
`package-windows.sh --require-signed` checks credentials right after loading them and exits with an error naming the missing variables (names only) before WiX or cargo runs. `release.yml` adds the flag when the tag has no `-` (same expression that already sets `--prerelease`): `vX.Y.Z` requires signing, `vX.Y.Z-rcN` does not. The rc build still signs whenever credentials exist. Logic lives in `scripts/lib/windows-signing.sh` as pure functions (`windows_signing_mode` → `azure|pfx|none`, `windows_require_signed MODE`), sourced by the script and tested from `cargo test` (below).

### Verification: `scripts/verify-windows.sh MSI [--require-signed]`
Runs in Git Bash on Windows, locally and as a release step after packaging:
1. A `-unsigned` file name with `--require-signed` fails; a `-unsigned` file without the flag must have no signature (`Get-AuthenticodeSignature` status `NotSigned`), so names never lie.
2. Signed: `signtool verify /pa /v` on the `.msi`; administrative extract (`msiexec /a <msi> /qn TARGETDIR=<tmp>`, with `MSYS_NO_PATHCONV=1`) and `signtool verify /pa /v` on the extracted `stint.exe`; for both, `Get-AuthenticodeSignature` must report `Valid` and a non-null `TimeStamperCertificate`.
3. Writes signer subject, thumbprint, issuer and timestamp time to `$GITHUB_STEP_SUMMARY` (stdout locally).

`package-windows.sh` also runs `signtool verify /pa` on `stint.exe` right after signing it, so a bad signature fails before WiX packs it.

### Timestamping
Artifact Signing certificates are valid for about three days; without an RFC 3161 timestamp a signature becomes invalid when the certificate expires. Both paths already pass `-tr … -td SHA256`; verification makes a missing timestamp fatal.

### Signature metadata
`signtool sign -d "<APP_NAME>" -du https://github.com/soylent-io/stint-time-tracker` so the product name and URL appear in the signature details (shown by Windows Installer and SmartScreen) instead of the MSI's temporary file name.

### Settings: variables vs. secrets
| Name | Kind | Reason |
|---|---|---|
| `AZURE_TENANT_ID`, `AZURE_CLIENT_ID` | secret | identifiers, not credentials; kept as secrets (no change, see Open Questions) |
| `AZURE_CLIENT_SECRET` | secret | credential |
| `AZURE_TRUSTED_SIGNING_ENDPOINT`, `AZURE_TRUSTED_SIGNING_ACCOUNT`, `AZURE_CERTIFICATE_PROFILE` | **variable** | not sensitive; as secrets GitHub masks them, which hides them in logs and error messages |
| `AZURE_CLIENT_SECRET_EXPIRES` (new, `YYYY-MM-DD`) | variable | drives the expiry check |
| `WINDOWS_PFX_BASE64`, `WINDOWS_PFX_PASSWORD` | secret | credential |

`push-ci-settings.sh` moves the three names to `VARIABLES` and adds the expiry name; when it sets a variable it deletes a secret of the same name if one exists (`gh secret delete`, ignoring "not found"), so an earlier push does not leave a stale secret behind. `release.yml` reads them as `vars.*`. Locally nothing changes: `.env` holds all of them. `windows_signing_mode` rejects an endpoint that is not `https://<region>.codesigning.azure.net[/]`, naming the variable, because a wrong region fails deep inside signtool with an opaque error.

### Client secret expiry: `cargo xtask secret-expiry NAME DATE [--warn-days N] [--warn-only]`
Entra client secrets last at most 24 months, and the expiry date cannot be read back from the secret. The maintainer records it in `AZURE_CLIENT_SECRET_EXPIRES`. The xtask command (pure function over `jiff::civil::Date`, unit-tested) prints a GitHub `::notice` when no date is set, nothing when more than N days (default 45) remain, `::warning` within N days and `::error` plus exit 1 when expired (`--warn-only`: `::warning` instead). It runs in `release.yml`'s `verify-version` job (fails an expired release early) and in `ci.yml`'s lint job with `--warn-only` (visible on every push to `main` weeks before a release). Alternative: a scheduled workflow opening an issue — more moving parts for the same effect.

Rotation (documented): create a new client secret in Entra, update `.env` (`AZURE_CLIENT_SECRET`, `AZURE_CLIENT_SECRET_EXPIRES`), run `scripts/push-ci-settings.sh`, tag an rc to prove it, then delete the old secret in Entra.

### Packaging smoke job
New `.github/workflows/packaging.yml`, on `pull_request` with `paths: [scripts/**, packaging/**, .github/workflows/release.yml, .github/workflows/packaging.yml]` and `workflow_dispatch`. Windows job: create a self-signed code-signing certificate (`New-SelfSignedCertificate -Type CodeSigningCert`), trust it in `LocalMachine\Root` (runner is admin; never done outside CI), export it as `.pfx` into `WINDOWS_PFX_*`, run `package-windows.sh --install-wix --require-signed` and `verify-windows.sh --require-signed`. A second step runs without credentials and checks that `--require-signed` fails before building. No repository secrets are used, so it also runs on fork PRs.

### SmartScreen
Signing replaces "Unknown publisher" with the validated name, but SmartScreen reputation is earned with downloads over time; neither EV nor Artifact Signing grants it instantly. `docs/install.md` keeps the "More info → Run anyway" note for early signed releases and adds how to check the publisher (file Properties → Digital Signatures, or `Get-AuthenticodeSignature`). Optional maintainer step: if Defender flags a signed release, submit it at the Microsoft Security Intelligence portal as a software developer.

### Platform differences
Windows only. macOS signing, notarization and its release gate: sign-macos-installer. Linux: unchanged, unsigned. This change alone modifies the general installers requirement "Signing when credentials exist" (unsigned output only for release candidates and local builds), for both platforms, so the two changes never modify the same requirement; each adds its own platform's gate and verification requirements. If sign-macos-installer is archived first, the old "No credentials" scenario contradicts its gate until this change is archived.

## Risks / Trade-offs

- [Identity validation takes up to 30 business days or is rejected] → rc tags keep shipping unsigned; final tags are blocked by design. Fallback `.pfx` only with an exportable certificate.
- [Artifact Signing client needs a .NET runtime and a pinned dlib] → `windows-latest` has .NET; the smoke job does not cover the Azure path, so the first rc with credentials is the end-to-end check (task 4.2).
- [Client secret leaked] → delete it in Entra (immediate), rotate as above; the app role only allows signing with this one profile.
- [Azure outage during a final release] → the build fails; re-run the job (the draft is only created when every build succeeds).
- [Self-signed cert in the smoke job hides a trust problem of the real chain] → the release run verifies real signatures with `/pa` against the public roots.

## Open Questions

- Is the maintainer's signing identity an organization in an eligible country, or an individual in the US/Canada? If neither, Artifact Signing is unavailable and the decision on a fallback provider is needed.
- Keep `AZURE_TENANT_ID`/`AZURE_CLIENT_ID` as secrets, or make them variables too?
- Later: replace the client secret with a GitHub OIDC federated credential (no expiry, no stored secret; local builds would then use `az login`)?
- Restrict all signing secrets to a GitHub Environment `release` limited to `v*` tags (affects push-ci-settings.sh and the update-signing key from add-auto-update too)?
