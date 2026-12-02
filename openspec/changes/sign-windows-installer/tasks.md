# Tasks

Tasks marked **Maintainer** need the maintainer (accounts, payment, identity documents, credentials); the implementing session prepares the docs they follow and does everything else. Tasks 2–3 do not need credentials and can be implemented before group 1 is done; group 4 needs it.

## 1. Credentials (maintainer)

- [ ] 1.1 Write the Azure Artifact Signing setup guide in `docs/release.md` ("Windows signing setup"): eligibility (organizations in the US, Canada, EU, UK, Australia, New Zealand, Japan, South Korea, Singapore, Switzerland, Norway, Israel; individuals only US/Canada; validation 1–30 business days), cost (Basic, ~$9.99/month), and steps 1.2–1.6 below with portal paths; the `.pfx` fallback with the hardware-key caveat (new OV certificates are usually not exportable); verify every variable name in the guide matches `dot.env`
- [ ] 1.2 **Maintainer:** in an Azure subscription, register the resource provider `Microsoft.CodeSigning`, create an Artifact Signing account (SKU Basic) in a region close to the runners (e.g. West Europe), and note its account name and regional endpoint (e.g. `https://weu.codesigning.azure.net`)
- [ ] 1.3 **Maintainer:** assign yourself the "Artifact Signing Identity Verifier" role on the account, create an identity validation (Public Trust, Organization — or Individual if eligible) and submit the documents; wait for approval (1–30 business days)
- [ ] 1.4 **Maintainer:** create a certificate profile (Public Trust) bound to the approved validation and note its name
- [ ] 1.5 **Maintainer:** create an Entra app registration and a client secret (at most 24 months; note the expiry date), and assign the app the role "Artifact Signing Certificate Profile Signer" on the certificate profile
- [ ] 1.6 **Maintainer:** fill `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`, `AZURE_TRUSTED_SIGNING_ENDPOINT`, `AZURE_TRUSTED_SIGNING_ACCOUNT`, `AZURE_CERTIFICATE_PROFILE` and `AZURE_CLIENT_SECRET_EXPIRES` in the main clone's `.env` (after task 3.1 is merged), run `scripts/push-ci-settings.sh`, store the client secret in the password manager, and add a calendar reminder 45 days before the expiry

## 2. Signing gate and verification

- [ ] 2.1 Add `scripts/lib/windows-signing.sh` with pure helpers `windows_signing_mode` (`azure`, `pfx` or `none` from the loaded variables; rejects an endpoint that is not `https://<region>.codesigning.azure.net[/]`, naming the variable) and `windows_require_signed MODE` (error naming missing variables, never values); use them in `scripts/package-windows.sh` and add `--require-signed`, checked before WiX and cargo run; unit-test both helpers from `crates/tt-app/tests/windows_signing_script.rs` (`#[cfg(unix)]`, runs `bash` with a cleared environment: each mode, incomplete sets, bad endpoint, require with and without credentials, no value printed)
- [ ] 2.2 In `scripts/package-windows.sh`, add `-d "$APP_NAME" -du <repository URL>` to `signtool sign` and run `signtool verify /pa` on `stint.exe` right after signing it; verify with the smoke job (3.3)
- [ ] 2.3 Add `scripts/verify-windows.sh MSI [--require-signed]` (Git Bash): `-unsigned` name rules, `signtool verify /pa /v` on the `.msi` and on `stint.exe` from an administrative extract, `Get-AuthenticodeSignature` status `Valid` with a timestamp, signer/issuer/thumbprint/timestamp to `$GITHUB_STEP_SUMMARY`; keep the name-rule decision in `windows-signing.sh` and cover it in the test file from 2.1; ShellCheck and actionlint clean
- [ ] 2.4 In `release.yml`, pass `--require-signed` to `package-windows.sh` and `verify-windows.sh` when the tag has no `-`, add the verification step after packaging, and read `AZURE_TRUSTED_SIGNING_ENDPOINT`, `AZURE_TRUSTED_SIGNING_ACCOUNT`, `AZURE_CERTIFICATE_PROFILE` from `vars`; actionlint clean
- [ ] 2.5 Document the release gate (final tags need signed Windows artifacts, rc tags may be unsigned) and the verification output in `docs/release.md`; add how users check the publisher and the SmartScreen reputation note to `docs/install.md`; verify the docs match the script flags

## 3. Settings, expiry and smoke job

- [ ] 3.1 In `scripts/push-ci-settings.sh`, move `AZURE_TRUSTED_SIGNING_ENDPOINT`, `AZURE_TRUSTED_SIGNING_ACCOUNT`, `AZURE_CERTIFICATE_PROFILE` to `VARIABLES`, add `AZURE_CLIENT_SECRET_EXPIRES`, and delete a same-named secret when setting a variable; update `dot.env` (Artifact Signing name, expiry variable, `.pfx` caveat) and the secrets table in `docs/release.md` (secret vs. variable column); verify with `--dry-run` against a test `.env`
- [ ] 3.2 Add `cargo xtask secret-expiry NAME DATE [--warn-days N] [--warn-only]` (pure status function over `jiff::civil::Date`: unknown, ok, warn, expired; GitHub annotations); run it in `release.yml` `verify-version` and in `ci.yml` lint with `--warn-only`; unit-test the boundaries (no date, invalid date, N+1, N, 0, −1 days, warn-only); document the rotation procedure in `docs/release.md`
- [ ] 3.3 Add `.github/workflows/packaging.yml` (pull requests touching packaging paths, `workflow_dispatch`): on `windows-latest`, a throwaway self-signed code-signing certificate trusted in `LocalMachine\Root`, `package-windows.sh --install-wix --require-signed` via the `.pfx` path and `verify-windows.sh --require-signed`; plus a step that expects `--require-signed` to fail without credentials; verify the job passes on the change's PR and document it in `docs/ci.md`

## 4. End to end

- [ ] 4.1 **Maintainer:** approve pushing a test tag `v<next>-rcN` once group 1 is done
- [ ] 4.2 Check the rc run: Windows build signed via Artifact Signing (not `.pfx`), verification summary shows the validated publisher and an ACS timestamp, no `-unsigned` Windows asset; record the result in this file
- [ ] 4.3 Manual (OS behavior): on a clean Windows 11 VM, download the signed `.msi` from the draft, check the SmartScreen dialog shows the publisher, install without admin rights and confirm `stint.exe` Properties → Digital Signatures shows the publisher and timestamp; record the result (alongside the unit tests of 2.1–3.2)
