# Design

## Context

`ci.yml` runs one `test` matrix job per target; the `x86_64-apple-darwin` entry uses `macos-15-intel`. `release.yml` already builds `macos-x86_64` on `macos-latest` with `scripts/package-macos.sh --target x86_64-apple-darwin`, which builds into `target/x86_64-apple-darwin/release/` and names the `.dmg` from the target (`stint_<ver>_macos_x86_64[-unsigned].dmg`). Nothing checks the binary's architecture.

`macos-latest` is macOS 26 on arm64. GitHub's arm64 image templates run `install-rosetta.sh` (`softwareupdate --install-rosetta --agree-to-license`), though the image READMEs don't list Rosetta.

## Goals / Non-Goals

**Goals:** no Intel macOS runner; x86_64 tests still run (under Rosetta 2); the x86_64 installer provably contains an x86_64 binary.

**Non-Goals:** a universal (`lipo`-merged) binary; changing the arm64, Windows or Linux jobs beyond the cache key.

## Decisions

- **Cross target via `CARGO_BUILD_TARGET`.** A step that runs only for matrix entries with `cross: true` adds the rustup target, makes sure Rosetta works, and exports `CARGO_BUILD_TARGET=x86_64-apple-darwin` to `$GITHUB_ENV`. Cargo and nextest both honor it, so the nextest and release-build commands stay identical for every entry. Alternative: a `--target` expression in each command — more noise, and adding `--target` to native jobs would split host and target artifacts for no gain.
- **Rosetta check, install only if missing.** `arch -x86_64 /usr/bin/true` succeeds when Rosetta is installed (a second or less); otherwise the step runs `softwareupdate --install-rosetta --agree-to-license`. Images ship Rosetta today, so the install is a fallback, not a per-run cost.
- **Own rust-cache key.** Both macOS entries now run on the same runner OS, arch and toolchain, so rust-cache's automatic key would collide. Every entry gets `key: ${{ matrix.target }}` (one-time cache miss for the other entries).
- **No clippy in the x86_64 job.** The code has no `target_arch`-specific items; lint results differ by OS, not CPU, and the arm64 macOS job already lints macOS code. Dropping it saves ~1 min.
- **Architecture check in `package-macos.sh`.** After the build, `lipo -archs` of the binary must equal the target's arch (`arm64`/`x86_64`); otherwise the script fails. Putting it in the script covers the release job and local builds alike. CI's test job runs nextest under Rosetta, which itself proves the test binaries are x86_64.
- **`rust-toolchain.toml` unchanged.** Listing `x86_64-apple-darwin` there would make every platform's `rustup toolchain install` download it.

## Risks / Trade-offs

- [Rosetta differs from real Intel hardware (e.g. AVX availability, timing)] → acceptable: the app has no arch-specific code; real Intel users are covered by the same binary built the same way.
- [A future image drops Rosetta] → the job installs it.
- [Apple ends Rosetta for general apps after macOS 27] → revisit then; the test job could fall back to build-only for x86_64.

## Expected timing

The arm64 job takes ~3 min; the x86_64 job should take somewhat longer (Rosetta tests, release build without cached x86_64 artifacts on the first run), roughly 4–6 min instead of 10:16.
