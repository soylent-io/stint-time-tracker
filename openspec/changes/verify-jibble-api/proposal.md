# Proposal

## Why

`add-jibble-provider` was finished without live access to Jibble: the credentials in
`.env` were rejected (`invalid_client`), possibly because Jibble's API needs a higher
plan. Its fixtures come from Jibble's published docs, and where the docs are silent the
provider uses the spec's fallbacks (single `In` switch with an `Out`+`In` fallback
constant, hour entry mode hidden, foreign changes detected by approved/locked periods
only). Each assumption is listed in `crates/tt-provider-jibble/API_NOTES.md`. This
change checks them against Jibble's test environment and switches on what is confirmed.

## What Changes

- Run the API spike (`crates/tt-provider-jibble/tests/spike.rs`, `JIBBLE_ENV=test`)
  and record the answers in `API_NOTES.md`.
- Replace the doc-based wiremock fixtures with responses recorded from the test
  environment (anonymized).
- Settle the constants in `crates/tt-provider-jibble/src/provider.rs`: `SWITCH`,
  `HOUR_ENTRY_CREATE`, `EDITOR_DETECTION`; enable hour entry mode and editor-based
  foreign-change detection if confirmed, with tests.
- Confirm which Jibble plan the API needs and who can create API credentials; update
  `docs/providers/jibble.md` and the setup steps.
- Run the manual contract-test workflow once and the manual connection check on macOS,
  Windows and Linux.
- Update the main `jibble-provider` spec where an assumption fails.

## Capabilities

### New Capabilities
<!-- none -->

### Modified Capabilities
- `jibble-provider`: only where the live check contradicts an assumption.

## Impact

- `crates/tt-provider-jibble` (constants, fixtures, `API_NOTES.md`), `docs/providers/jibble.md`.
- Needs Jibble test-environment API credentials (`JIBBLE_CLIENT_ID`,
  `JIBBLE_CLIENT_SECRET`, `JIBBLE_ENV=test` in the main clone's `.env`) and, for the
  contract job, the same as repository secrets.
- Depends on `add-jibble-provider` (5).
