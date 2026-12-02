# Proposal

## Why

The provider lanes (Clockify, Kimai, solidtime, Toggl) reported follow-ups that belong in core: a create retried after an app restart can make a duplicate (Clockify and Toggl remember lost answers only in memory), a rate limit shows as "<Provider> error: …" and is retried on the normal backoff, small helpers are copied across provider crates, the activity selector depends on per-provider guessing, and Kimai's plain-`http://` warning appears only after verification. See `openspec/references/architecture.md` for the provider trait and sync engine.

## What Changes

- The sync queue stores an "outcome unknown" flag per queued operation when a provider call failed without a definite answer (no response or 5xx). The engine passes it to the provider on `SyncTarget::outcome_unknown`, also after a restart, so the provider looks up the entry before creating it again. Clockify uses it instead of its in-memory set of request keys.
- New `ProviderError::RateLimited { retry_after, message }`. The engine defers the account's pushes, pulls and catalog refreshes until the quota resets (`Retry-After` or one minute), and the status bar says sync is delayed instead of showing a provider error. Clockify's, Kimai's and solidtime's 429s map to it; `ProviderError::from_status(429)` does too.
- Shared provider helpers in `tt-core`: `provider::wire_time`, `provider::whole_seconds`, `SyncTarget::without_remote`, `ProviderError::outcome_unknown`, and, behind a new `http` feature, `tt_core::http` (HTTP client defaults, network error, JSON parse error, `Retry-After`, rate-limit error, server URL parsing, plain-http check). solidtime, Clockify and Kimai use them. Toggl and Jibble are left unchanged; they can adopt the same APIs later.
- The activity field is shown only when the provider supports activities and the cached catalog has an active activity (or the provider requires one).
- A provider crate can register a pure check that warns about the credentials as typed (`ProviderRegistry::with_check`). The connect dialog shows them under the fields before verification; Kimai and solidtime warn about a plain-`http://` server URL that is not this computer.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `entry-sync`: retries after a lost answer look up the entry first, also after a restart; rate limits delay sync until the quota resets and show as "sync delayed".
- `provider-accounts`: the activity field follows the cached catalog; the connect dialog shows credential warnings while the credentials are typed.
- `clockify-provider`: a persistent 429 delays sync until `Retry-After` instead of a generic retryable error.
- `kimai-provider`: the plain-HTTP warning shows as soon as the URL is entered.

## Impact

- `tt-core`: `provider.rs` (error variant, helpers), `model.rs` (`SyncTarget`), store migration 0002 (`sync_queue.outcome_unknown`), `sync/push.rs`, `sync/connectivity.rs` (`Connectivity::Delayed`), `worker.rs` (rate-limit gate, catalog-derived capabilities), `registry.rs` (`ProviderInfo` credential warnings), new `http.rs` behind the `http` feature (optional `reqwest`, `rustls`).
- `tt-app`: status bar text for `Delayed`; connect dialog warnings.
- `tt-provider-clockify`, `tt-provider-kimai`, `tt-provider-solidtime`: shared helpers, 429 mapping, `outcome_unknown` (Clockify), `credential_warnings` (Kimai, solidtime).
- Not touched: `tt-provider-toggl`, `tt-provider-jibble` (being reworked in other sessions).
