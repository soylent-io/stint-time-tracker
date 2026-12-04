# Proposal

## Why

CI tests `x86_64-apple-darwin` on `macos-15-intel`, GitHub's last Intel macOS image, supported only until August 2027. It is also the slowest CI job (10:16 on rc4, 2:45 of it cache restore). Apple Silicon runners can build x86_64 and run the tests under Rosetta 2.

## What Changes

- CI's `test (x86_64-apple-darwin)` job runs on `macos-latest` (Apple Silicon) with the x86_64 target installed; nextest and the release build target `x86_64-apple-darwin`, and the tests run under Rosetta 2. The job gets its own rust-cache key and drops its clippy step, which duplicated the arm64 job's.
- The release workflow keeps cross-compiling the `macos-x86_64` installer on `macos-latest` (already the case); `scripts/package-macos.sh` now fails unless the binary has exactly the requested architecture.
- `docs/ci.md` and `docs/release.md` describe the runners.

## Capabilities

### New Capabilities

None. CI has no spec of its own; its job layout is documented in `docs/ci.md`.

### Modified Capabilities

- `installers`: "Tag-driven release" no longer says native runners; the x86_64 `.dmg` is built on Apple Silicon and its binary architecture is checked.

## Impact

- `.github/workflows/ci.yml`, `.github/workflows/release.yml` (comment only), `scripts/package-macos.sh`
- `docs/ci.md`, `docs/release.md`
- No Intel macOS runner is used anymore. `rust-toolchain.toml` is unchanged: the jobs add the x86_64 target themselves, so other platforms don't download it.
