# Design

## Context

Releases are draft GitHub Releases with per-platform artifacts and `SHA256SUMS` (add-installers). The Windows MSI installs per user, so it can upgrade without admin rights. Linux packages are installed system-wide by the package manager. Update install strategies per OS are listed in `openspec/references/architecture.md` (platform matrix). Motivation: see proposal.md.

## Goals / Non-Goals

**Goals:**
- Updates cannot be spoofed by a compromised download host or network: trust is anchored in a public key compiled into the app.
- Small: no extra helper executable on Windows or Linux.

**Non-Goals:**
- Delta updates, update channels (beta), rollback to an older version.
- Installing deb/rpm updates (needs root; belongs to a future package-repository change).

## Decisions

### Manifest on GitHub Releases
`https://github.com/soylent-io/stint-time-tracker/releases/latest/download/latest.json`, shape:
```json
{ "version": "1.3.0", "pub_date": "...", "notes_url": "https://github.com/.../releases/tag/v1.3.0",
  "platforms": {
    "darwin-aarch64": { "url": "...dmg", "size": 123, "signature": "<minisign sig>" },
    "darwin-x86_64": { ... }, "windows-x86_64": { ... },
    "linux-x86_64-deb": { ... }, "linux-x86_64-rpm": { ... } } }
```
`latest.json` itself is signed (`latest.json.minisig`). `releases/latest` only resolves published (non-draft) releases, so publishing the draft is the release gate. Alternative: own update server — rejected, extra infrastructure.

### Own small updater with `minisign-verify` instead of `cargo-packager-updater`
`cargo-packager-updater` handles manifest + signature + install, but expects cargo-packager's formats and manifest conventions and pulls more dependencies. Our formats come from different tools (add-installers) and install steps are short, so an in-house module (~500 lines) with `minisign-verify` (verification only, no key handling) keeps control and size. Revisit if install logic grows.

### Keys
Ed25519 key pair generated with `scripts/gen-update-key.sh` (minisign; secret kept outside the repo, public key in `packaging/update-signing.pub`). Public key embedded in `tt-app` at build time; secret key and password stored as release secrets (`UPDATE_SIGNING_KEY`, `UPDATE_SIGNING_KEY_PASSWORD`). Key rotation = ship a release containing the new public key signed with the old key.

### Check schedule
On startup (after a 30 s delay so launch stays fast), then every 24 h via an `iced::time::every` subscription driving a `Task::perform` check; manual check bypasses the "skip version" setting. Network errors are logged and retried at the next interval; manual check reports the error to the user. Versions compared with `semver`; pre-releases ignored.

### Install flow
1. Download artifact to `<cache_dir>/updates/` with resume-safe temp file; verify size and minisign signature; delete on mismatch.
2. Ask the user ("Install and restart" / "Later" / "Skip this version"). If a timer is running, the dialog says it keeps running across the restart; the running entry is persisted in the local store (add-provider-framework), so nothing is stopped.
3. Platform step:
   - **macOS**: mount dmg (`hdiutil attach -nobrowse -readonly`), verify the code signature of the contained `.app` matches the running app's Team ID (when signed), copy to a temp dir next to the current bundle, atomically swap (`rename`), detach, relaunch via `open -n` after the current process exits. If the bundle location is not writable (e.g. installed by an admin into `/Applications` and user is not admin), fall back to opening the dmg for manual install.
   - **Windows**: spawn `msiexec /i <file> /passive /norestart` detached, then quit; the MSI's `MajorUpgrade` replaces the old version and a post-install action relaunches the app.
   - **Linux**: show notification with "Open release page"; no download.

### Install type detection
At startup the app records its install kind: macOS `.app` path, Windows MSI (ProductCode in registry), Linux package (`dpkg -S`/`rpm -qf` on the binary) or "dev build" (no updates offered, manual check says so).

### Release workflow extension
After `publish` collects artifacts (add-installers), a step signs each artifact with `minisign -S`, writes `latest.json`, signs it, and uploads both to the draft release. Unsigned (`-unsigned`) macOS/Windows artifacts are still listed: Ed25519 signatures protect integrity independently of OS code signing.

## Risks / Trade-offs

- [App in `/Applications` owned by root] → fall back to opening the dmg; documented.
- [Gatekeeper quarantine on replaced bundle] → downloaded via our own HTTP client, so no `com.apple.quarantine` attribute is set; signed + notarized builds pass Gatekeeper anyway.
- [Lost signing key] → users must reinstall manually once; key backup procedure in `docs/release.md`.
- [GitHub rate limits] → `releases/latest/download/` is a redirect to a CDN asset, not the REST API; 24 h interval keeps traffic minimal.
- [MSI relaunch fails] → next login autostart (if enabled) or user launches manually; the timer state is in the local store.
