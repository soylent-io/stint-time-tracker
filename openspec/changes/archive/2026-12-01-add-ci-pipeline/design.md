# Design

## Context

Workspace layout and platform targets: `openspec/references/architecture.md`. Footprint targets: `openspec/config.yaml`. Repository is hosted on GitHub. Motivation: see proposal.md.

## Goals / Non-Goals

**Goals:**
- Every PR is built, linted and tested on every supported OS/arch.
- License and advisory problems fail the build.
- A typical cached PR run finishes in under 15 minutes.

**Non-Goals:**
- Packaging, signing and releases (add-installers).
- GUI end-to-end tests; UI logic is covered by `update` unit tests and `iced_test` view tests.

## Decisions

### Job layout
- `lint` (ubuntu-latest): `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check`. Fast fail before the matrix.
- `test` matrix (needs `lint`):

  | runner | target |
  |---|---|
  | `macos-latest` | `aarch64-apple-darwin` |
  | `macos-15-intel` | `x86_64-apple-darwin` |
  | `windows-latest` | `x86_64-pc-windows-msvc` |
  | `ubuntu-latest` | `x86_64-unknown-linux-gnu` |

  Steps: `cargo nextest run --workspace --locked`, `cargo build --release -p tt-app --locked`, size check.
- `fail-fast: false` so one OS failure does not hide others.

Alternative for Intel macOS: cross-compile on `macos-latest` with `--target x86_64-apple-darwin` — builds but cannot run tests on arm64 without Rosetta guarantees. `macos-13` is retired; use `macos-15-intel`, GitHub's last Intel image, and switch to cross-compile + build-only when it is retired.

### Linux dependencies
Install via apt before building: `libfontconfig1-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev libxss-dev libdbus-1-dev libgl1-mesa-dev pkg-config`. Kept in one composite action (`.github/actions/linux-deps`) so release.yml reuses it.

### Headless UI tests
UI tests call `update` directly and use `iced_test` (headless simulator with the tiny-skia renderer), so no display or Xvfb is required. Tests that touch platform APIs (idle, tray) are behind `#[ignore]` or feature flags and run manually.

### cargo-deny
`deny.toml`:
- Licenses allow-list: MIT, Apache-2.0, BSD-2/3-Clause, ISC, Zlib, Unicode-3.0, MPL-2.0, plus the permissive 0BSD, BSL-1.0 and CC0-1.0 found in the current lockfile. No copyleft exceptions: iced and iced_aw are MIT.
- Advisories: deny vulnerabilities and unmaintained, with reviewed exceptions listed inline.
- Sources: crates.io only.

### Binary-size report
After the release build, `cargo xtask size-report <binary> <label>` writes the binary size to the job summary and emits a GitHub `::warning` above the ~20 MB target; it never fails the job. The target is read from `openspec/config.yaml`, like `cargo xtask footprint`, so it has one source of truth (replaces an env var plus bash script).

### Caching and concurrency
`Swatinem/rust-cache@v2` keyed by OS + target. `concurrency: { group: ci-${{ github.ref }}, cancel-in-progress: true }`. Tools installed with `taiki-e/install-action` (nextest, cargo-deny) for prebuilt binaries.

### Actions pinning and permissions
Third-party actions pinned to a full commit SHA; Dependabot keeps them current. Workflow `permissions: contents: read`.

### Dependabot
Weekly updates for `cargo` (grouped minor/patch) and `github-actions`.

## Risks / Trade-offs

- [macOS runners are slow and billed at a multiplier on private repos] → Intel job runs only on `main` pushes and PRs touching `crates/tt-platform` or `Cargo.lock` if cost becomes an issue.
- [`macos-13` retirement] → documented fallback to cross-compile, build-only.
- [iced compile times] → rust-cache; `opt-level` for deps in dev profile kept at 1.
