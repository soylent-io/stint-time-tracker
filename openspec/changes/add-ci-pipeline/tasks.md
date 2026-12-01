# Tasks

## 1. Lint job

- [ ] 1.1 Add `.github/workflows/ci.yml` with `lint` job (fmt check, clippy `-D warnings`, `--locked`), `permissions: contents: read`, concurrency cancel; verify a PR with a formatting error fails the job
- [ ] 1.2 Add `deny.toml` (permissive license allow-list, advisories, sources) and `cargo deny check` step; verify it passes on the current lockfile and fails when a GPL crate is added in a test branch

## 2. Test matrix

- [ ] 2.1 Add composite action `.github/actions/linux-deps` installing the Linux dev packages; verify the Linux job builds `tt-app`
- [ ] 2.2 Add `test` matrix (macos-latest arm64, macos-13 x86_64, windows-latest, ubuntu-latest) running `cargo nextest run --workspace --locked` with `fail-fast: false`; verify all four jobs pass on `main`
- [ ] 2.3 Add `.config/nextest.toml` (CI profile with retries 1 and JUnit output) and upload the JUnit report as an artifact; verify the report appears on a run
- [ ] 2.4 Add `Swatinem/rust-cache` and `taiki-e/install-action`; verify a second run on the same branch restores the cache

## 3. Size report

- [ ] 3.1 Add release build + bash size report with `TARGET_BINARY_BYTES` env (~20 MB), writing the size to `$GITHUB_STEP_SUMMARY` and a `::warning` when larger; verify the job shows the warning and still succeeds when the target is temporarily lowered below the actual size

## 4. Maintenance

- [ ] 4.1 Pin third-party actions to commit SHAs and add `.github/dependabot.yml` (cargo grouped weekly, github-actions weekly); verify Dependabot shows both ecosystems in the repo Insights tab
- [ ] 4.2 Document CI jobs, local equivalents (`cargo nextest`, `cargo deny`) and required branch-protection checks in `docs/ci.md`; verify the local commands run as written
