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

The `test` jobs start after `lint` passes and don't cancel each other when one fails. Each uploads its JUnit report (`junit-<target>`).

No job uses an Intel runner (GitHub retires them in August 2027). The x86_64 macOS job sets `CARGO_BUILD_TARGET` on Apple Silicon and installs Rosetta 2 if the image lacks it. Each `test` job caches under its own key (the target), since both macOS jobs share runner OS and architecture.

Linux system packages come from the composite action `.github/actions/linux-deps`, which other workflows reuse. Actions are pinned to commit SHAs; Dependabot (`.github/dependabot.yml`) updates them and Cargo dependencies weekly. cargo-deny and cargo-nextest versions are pinned in `ci.yml` and bumped by hand.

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

Size report for a local release build:

```bash
cargo build --release -p tt-app --locked && cargo xtask size-report target/release/stint
```

To lint the workflows, run `actionlint` in the repository root (uses ShellCheck when installed).

## cargo-deny

`deny.toml` allows only the permissive licenses it lists, denies vulnerable, unmaintained and yanked crates and allows crates.io as the only source. Reviewed advisory exceptions go into `[advisories] ignore` with a reason.

## Branch protection

A maintainer sets every job in the table above as a required status check on `main` (Settings → Branches).
