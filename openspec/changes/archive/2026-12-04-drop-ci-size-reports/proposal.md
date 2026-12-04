# Proposal

## Why

The footprint targets are desired values, not requirements. The maintainer does not want sizes measured during CI builds or reported for release artifacts: the steps add log noise and job time for numbers nobody acts on.

## What Changes

- CI's `test` jobs no longer run `cargo xtask size-report` on the release binary (they still build it).
- The release workflow no longer reports installer sizes.
- Footprint (binary size, memory, CPU) is measured only on demand with `cargo xtask footprint` / `cargo xtask size-report`; the targets stay in `openspec/config.yaml` as guidance.

## Impact

- `.github/workflows/ci.yml`, `.github/workflows/release.yml`
- `openspec/config.yaml` (footprint wording), `docs/ci.md`
- Specs: installers (size report requirement removed), app-shell (footprint measured on demand)
