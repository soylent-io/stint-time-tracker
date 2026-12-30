# CI

`.github/workflows/ci.yml` runs on pushes to `main` and on pull requests. A newer push to the same branch cancels the running workflow.

## Jobs

| Job | Runner | Steps |
|---|---|---|
| `lint` | `ubuntu-latest` | `cargo fmt --check`, clippy with `-D warnings`, `cargo deny check` |
| `test (aarch64-apple-darwin)` | `macos-latest` | clippy (not on Linux, which `lint` covers), nextest, release build |
| `test (x86_64-pc-windows-msvc)` | `windows-latest` | same |
| `test (x86_64-unknown-linux-gnu)` | `ubuntu-latest` | same |
| `test (x86_64-apple-darwin)` | `macos-latest` | nextest (under Rosetta 2) and release build for x86_64; no clippy (the arm64 job lints macOS code) |
| `ios` | `xcode-27` (macOS 27, Apple silicon), pinned Xcode | clippy for `aarch64-apple-ios`, `aarch64-apple-ios-sim` and `x86_64-apple-ios`; unsigned debug app for the simulator |
| `android` | `ubuntu-latest` | clippy for `aarch64-linux-android` and `x86_64-linux-android` through `cargo-ndk`; debug APK, uploaded as `stint-android-debug` |

The other jobs start after `lint` passes; the `test` jobs don't cancel each other when one fails. Each `test` job uploads its JUnit report (`junit-<target>`).

No job uses an Intel runner (GitHub retires them in August 2027). The x86_64 macOS job sets `CARGO_BUILD_TARGET` on Apple Silicon and installs Rosetta 2 if the image lacks it. Each `test` job caches under its own key (the target), since both macOS jobs share runner OS and architecture.

Tools come from composite actions, which `release.yml` reuses: `.github/actions/linux-deps` (system packages), `ios-tools` (Xcode, Rust targets, XcodeGen) and `android-tools` (Rust targets, cargo-ndk). Actions are pinned to commit SHAs; Dependabot (`.github/dependabot.yml`) updates them and Cargo dependencies weekly. cargo-deny, cargo-nextest, cargo-ndk, XcodeGen and Xcode versions are pinned in `ci.yml` and these actions and bumped by hand.

## Run locally

Tools: see Prerequisites in the README. Then:

```bash
cargo fmt --all --check
```

```bash
cargo deny --locked check
```

```bash
cargo clippy --workspace --all-targets --locked -- -D warnings
```

```bash
cargo nextest run --workspace --locked
```

x86_64 macOS tests on an Apple Silicon Mac (needs Rosetta 2 and `rustup target add x86_64-apple-darwin`):

```bash
cargo nextest run --workspace --locked --target x86_64-apple-darwin
```

`--profile ci` also writes `target/nextest/ci/junit.xml` (profile in `.config/nextest.toml`).

Clippy for another OS (check only; needs the target from the README):

```bash
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
```

Clippy for iOS and Android (tools in `docs/mobile.md`). `xtask` is a desktop tool and is left out:

```bash
cargo clippy --workspace --exclude xtask --locked --target aarch64-apple-ios --target aarch64-apple-ios-sim --target x86_64-apple-ios -- -D warnings
```

```bash
cargo ndk -t arm64-v8a -t x86_64 --platform 26 clippy --workspace --exclude xtask --locked -- -D warnings
```

Size report for a local release build:

```bash
cargo build --release -p tt-app --locked && cargo xtask size-report target/release/stint
```

To lint the workflows, run `actionlint` in the repository root (uses ShellCheck when installed).

## cargo-deny

`deny.toml` allows only the permissive licenses it lists, denies vulnerable, unmaintained and yanked crates and allows crates.io as the only source. Reviewed advisory exceptions go into `[advisories] ignore` with a reason.

## Branch protection

A maintainer sets every job in the table above as a required status check on `main` (Settings → Branches).
