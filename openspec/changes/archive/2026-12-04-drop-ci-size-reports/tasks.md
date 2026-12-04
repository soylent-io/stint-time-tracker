# Tasks

## 1. Workflows

- [x] 1.1 Remove the "Size report" step from `.github/workflows/ci.yml` (keep the release build); verify the workflow has no other `size-report` call
- [x] 1.2 Remove the "Size report" step from `.github/workflows/release.yml`; verify with `grep -r size-report .github`

## 2. Docs

- [x] 2.1 Update `openspec/config.yaml` (footprint measured on demand, not in CI) and `docs/ci.md` (job table, summary text); keep the local `cargo xtask size-report` instructions
