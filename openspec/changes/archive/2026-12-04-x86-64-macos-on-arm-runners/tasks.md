# Tasks

## 1. CI

- [x] 1.1 In `.github/workflows/ci.yml`, run the `x86_64-apple-darwin` entry on `macos-latest` with `cross: true`; add a step (cross entries only) that adds the target, checks Rosetta with `arch -x86_64 /usr/bin/true` and installs it if missing, and exports `CARGO_BUILD_TARGET`; give rust-cache `key: ${{ matrix.target }}`; skip clippy for cross entries. Verify with `actionlint`
- [x] 1.2 Verify locally that `CARGO_BUILD_TARGET=x86_64-apple-darwin cargo nextest run --workspace --locked --profile ci` builds into `target/x86_64-apple-darwin/` and passes, and that `target/nextest/ci/junit.xml` is written
- [x] 1.3 Update `docs/ci.md` (job table, Intel note, local command for x86_64 under Rosetta)

## 2. Release

- [x] 2.1 In `scripts/package-macos.sh`, fail unless `lipo -archs` of the binary equals the target's arch; verify with `cargo build --release -p tt-app --locked --target x86_64-apple-darwin` then `scripts/package-macos.sh --target x86_64-apple-darwin --no-build --out <tmp>`, and that a mismatched binary is rejected
- [x] 2.2 Update the comment in `.github/workflows/release.yml` and `docs/release.md` (both macOS installers built on Apple Silicon, x86_64 cross-compiled and checked); verify with `actionlint`

## Workflow follow-up

- `/simplify`, `/code-review` loop, archive, mark ✅ in the execution plan, commit.
- After merge: the rc5 tag exercises the release job; CI on `main` exercises the test job.
