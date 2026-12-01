# Proposal

## Why

The app targets three operating systems and two CPU architectures on macOS; breakage on a platform nobody runs locally must surface on every pull request, not at release time. Footprint and license rules also need an automatic gate.

## What Changes

- `.github/workflows/ci.yml` running on pushes to `main` and on pull requests:
  - `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo nextest run --workspace` on macOS (arm64 and x86_64), Windows x64 and Linux x64
  - `cargo-deny` for licenses, advisories, bans and sources
  - release build plus binary-size report against the ~20 MB target (warning only, see `openspec/config.yaml`)
- Build caching (`Swatinem/rust-cache`) and cancellation of superseded runs.
- Dependabot for Cargo dependencies and GitHub Actions.

## Capabilities

### New Capabilities

None. Tooling only; no user-visible behavior changes, so this change sets `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- New files: `.github/workflows/ci.yml`, `.github/dependabot.yml`, `deny.toml`, `.config/nextest.toml`.
- Branch protection on `main` should require the CI jobs (repository setting, done by a maintainer).
- add-installers extends this setup with `release.yml`.
