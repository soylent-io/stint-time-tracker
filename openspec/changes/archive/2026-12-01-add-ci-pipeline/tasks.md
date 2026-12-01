# Tasks

## 1. Lint job

- [x] 1.1 Add `.github/workflows/ci.yml` with `lint` job (fmt check, clippy `-D warnings`, `--locked`), `permissions: contents: read`, concurrency cancel; verify a PR with a formatting error fails the job
  - Verified locally: actionlint (with ShellCheck) clean; fmt and clippy pass. Open (needs a CI run): a PR with a formatting error fails `lint`.
- [x] 1.2 Add `deny.toml` (permissive license allow-list, advisories, sources) and `cargo deny check` step; verify it passes on the current lockfile and fails when a GPL crate is added in a test branch
  - Verified locally: `cargo deny --locked check` passes; a temporary GPL-3.0 workspace crate fails `licenses`. Five unmaintained transitive crates (no safe upgrade) are ignored with reasons in `deny.toml`.

## 2. Test matrix

- [x] 2.1 Add composite action `.github/actions/linux-deps` installing the Linux dev packages; verify the Linux job builds `tt-app`
  - Verified locally: clippy for `x86_64-unknown-linux-gnu` passes (cross-check). Open (needs a CI run): Linux job builds `tt-app`.
- [x] 2.2 Add `test` matrix (macos-latest arm64, macos-13 x86_64, windows-latest, ubuntu-latest) running `cargo nextest run --workspace --locked` with `fail-fast: false`; verify all four jobs pass on `main`
  - Verified locally: nextest passes on macOS x86_64; clippy cross-checks for Windows and Linux pass. `macos-13` is retired, so the Intel job uses `macos-15-intel` (design updated). Open (needs a CI run): all four jobs pass.
- [x] 2.3 Add `.config/nextest.toml` (CI profile with retries 1 and JUnit output) and upload the JUnit report as an artifact; verify the report appears on a run
  - Verified locally: `--profile ci` writes `target/nextest/ci/junit.xml`. Open (needs a CI run): report appears as an artifact.
- [x] 2.4 Add `Swatinem/rust-cache` and `taiki-e/install-action`; verify a second run on the same branch restores the cache
  - Open (needs two CI runs): cache restore on the second run.

## 3. Size report

- [x] 3.1 Add release build + bash size report with `TARGET_BINARY_BYTES` env (~20 MB), writing the size to `$GITHUB_STEP_SUMMARY` and a `::warning` when larger; verify the job shows the warning and still succeeds when the target is temporarily lowered below the actual size
  - Implemented as `cargo xtask size-report` reading the target from `openspec/config.yaml` (design updated); unit tests cover the summary and the warning threshold, and a local run on the release binary printed 5.0 MB vs ~20.0 MB. Open (needs a CI run): warning shown in the job.

## 4. Maintenance

- [x] 4.1 Pin third-party actions to commit SHAs and add `.github/dependabot.yml` (cargo grouped weekly, github-actions weekly); verify Dependabot shows both ecosystems in the repo Insights tab
  - Open (needs a push to GitHub): Dependabot Insights shows both ecosystems.
- [x] 4.2 Document CI jobs, local equivalents (`cargo nextest`, `cargo deny`) and required branch-protection checks in `docs/ci.md`; verify the local commands run as written
  - Verified locally: every command in `docs/ci.md` ran as written. Dev environment setup added to README Prerequisites.

## Also fixed

- Windows single-instance pipe squatting (open finding from add-app-foundation): the pipe name uses the user SID instead of `USERNAME`, and `send` checks that the pipe's server process runs as the current user (token SID via `windows-sys`), failing with `PermissionDenied` otherwise (same session if the token of an elevated instance is unreadable); startup then continues without the single-instance check and logs why. The listener's access list grants only the user SID and SYSTEM, so an elevated instance stays reachable from normal launches. Verified by clippy for `x86_64-pc-windows-msvc`; open (needs a CI run): the Windows single-instance, SID and access-list tests pass; elevated vs normal launch is a manual Windows check.
