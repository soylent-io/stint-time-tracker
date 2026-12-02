# Tasks

## 1. Shared provider helpers

- [x] 1.1 Add `provider::wire_time`, `provider::whole_seconds`, `ProviderError::outcome_unknown`, and `SyncTarget::without_remote` to `tt-core`, with unit tests
- [x] 1.2 Add the `http` feature and `tt_core::http` (client defaults, network error, JSON parse error, `Retry-After`, rate-limit error, `api_base`, plain-http warning) with unit tests
- [x] 1.3 Use them in the solidtime, Clockify and Kimai crates and delete their copies; their tests stay green

## 2. Durable outcome-unknown flag

- [x] 2.1 Migration 0002 adds `sync_queue.outcome_unknown`; `QueueItem` reads it; a store method marks it; store tests cover migration and marking
- [x] 2.2 Push marks the flag on outcome-unknown failures and passes it on `SyncTarget::outcome_unknown`; engine tests with the fake provider cover a create retried after reopening the store (adopted, not duplicated), a 4xx (not marked), and a later 429 (flag kept)
- [x] 2.3 Document the flag in the provider contract; Clockify uses it instead of its in-memory request-key set; wiremock tests cover the lookup with the flag and no lookup without it

## 3. Rate limits

- [x] 3.1 Add `ProviderError::RateLimited` (wait bounded to 1 s … 24 h); `from_status(429)` maps to it; push defers the item until the reset without counting an attempt; tests
- [x] 3.2 `Tracker` records the delay; `Connectivity::Delayed`; tests for status order and clearing
- [x] 3.3 Worker holds pushes, pulls and catalog refreshes until the reset, then resumes; worker test with the fake provider
- [x] 3.4 Status bar text for `Delayed`; app test
- [x] 3.5 Clockify, Kimai and solidtime map 429 to `RateLimited` with `Retry-After`; wiremock tests; update Clockify's provider docs if they mention the old message

## 4. Activities from the cached catalog

- [x] 4.1 `catalog::effective_capabilities`; the worker applies it for the current account; unit and worker tests (no activities → hidden and refused; required → shown)

## 5. Credential warnings in the connect flow

- [x] 5.1 `ProviderInfo::credential_warnings` (`CredentialCheck`) registered with `ProviderRegistry::with_check`; registry test
- [x] 5.2 Kimai and solidtime warn about a plain-http server URL; unit tests
- [x] 5.3 The connect dialog shows the warnings under the fields while typing; app test

## Workflow follow-up

- fmt, clippy `-D warnings`, `cargo test --workspace`, `cargo deny check`
- `/simplify`, `/code-review` loop (at most 5 rounds)
- `/opsx:archive harden-provider-sync`, mark ✅ in the execution plan, commit
