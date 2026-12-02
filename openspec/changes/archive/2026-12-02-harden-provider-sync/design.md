# Design

## Context

See proposal.md - Why. Today:

- `SyncTarget::request_key` (not stored) is the only retry signal a provider gets. Clockify keeps every create's key in a `HashSet` and looks the entry up on a second attempt; Toggl keeps keys whose answer was lost. Both sets are lost on restart. Kimai and solidtime look up before every create.
- `ProviderError::from_status(429)` is `Service` (retryable, normal backoff, footer "<Provider> error"). Clockify retries 429s twice in its client (waits ≤ 30 s), then returns `Service { 429, "Rate limited by Clockify" }`.
- `wire_time`, `whole_seconds`, `without_remote`, `network()` and `parse()` exist in several provider crates with the same bodies; the HTTP client setup (rustls provider, 30 s timeout, user agent, no redirects) is repeated in each `Client::new`.
- The start, edit and idle forms show the activity field from `Capabilities::activities` alone; Toggl flips that flag from its catalog, the others always say yes.
- Kimai reports the plain-http warning in `Identity::warnings`, so it shows only after verification.

## Goals / Non-Goals

**Goals:** durable lost-answer flag usable by any provider; one rate-limit path from provider to footer; one copy of the shared helpers; APIs that Toggl and Jibble can switch to without core changes.

**Non-Goals:** changing `tt-provider-toggl` or `tt-provider-jibble`; making Kimai and solidtime skip their lookup-before-create when the flag is not set (possible later to save a request per create); per-endpoint rate-limit buckets.

## Decisions

### Outcome-unknown flag on the queue row

- Migration 0002 adds `sync_queue.outcome_unknown INTEGER NOT NULL DEFAULT 0`. `QueueItem` gets `outcome_unknown: bool`.
- `push::handle_failure` sets it (sticky until the row is removed) when `ProviderError::outcome_unknown()` is true: `Network(_)` or `Service` with a 5xx status. A later 429 or 4xx does not clear it, since the earlier attempt may still have succeeded.
- `keyed_target` copies it to `SyncTarget::outcome_unknown` (`#[serde(skip)]`, like `request_key`). Providers read the target, not a memory set.
- Alternative: the engine looks the entry up itself via `Provider::list` + `matches_local`. Rejected: providers already have cheaper, more precise lookups (Clockify's in-progress endpoint, Kimai's minute rounding, Jibble's client-generated ids that need no lookup), and a generic `list` would cost a full page of entries per retry.
- Clockify replaces `attempted`/`retried`/`done` with `target.outcome_unknown`. Behavior change: a retry after a 4xx no longer looks up (the 4xx proved nothing was created).

### Rate limits

- `ProviderError::RateLimited { retry_after: Option<SignedDuration>, message }`, class `Retryable`, `is_network() == false`, `outcome_unknown() == false`. `from_status(429, m)` returns it with `retry_after: None`.
- `ProviderError::rate_limit_wait()` is `retry_after.unwrap_or(1 min)` clamped to 1 s … 24 h: a reset "now" still schedules a push, and a bogus far reset cannot overflow timestamps or stop sync for days.
- Push: a rate-limited item is deferred by that wait without counting an attempt; the batch stops.
- `connectivity::Tracker` records `delayed_until` on `RateLimited` (an HTTP answer, so the host is reachable and any service error is cleared). Other outcomes keep it until it passes: they may answer requests sent before the limit. `Tracker::delayed_until(now)` returns it while in the future. `status()` returns `Connectivity::Delayed { provider, until, pending }` after Offline and ProviderError and before Syncing.
- Worker gate: `spawn_push`, `start_pull` and `spawn_catalog` check `tracker.delayed_until(now)`; while delayed they set their timer to `until` (keeping a pending pull range) and send nothing. Checks (`ping`) are skipped while delayed: the 429 proved the service reachable.
- Footer: "Sync delayed by <Provider>'s rate limit until HH:MM · N changes waiting" (icon "⏸"), click does nothing.
- Clockify keeps its short in-client retries; beyond them it returns `RateLimited` with the `Retry-After` it got. Kimai and solidtime map 429 through `tt_core::http::rate_limited`.

### Shared helpers

- `tt_core::provider`: `wire_time(t) -> String` (UTC, whole seconds, `Z`), `whole_seconds(t)`, `ProviderError::outcome_unknown()`.
- `SyncTarget::without_remote()` in `model.rs`.
- `tt_core::http` behind feature `http` (optional `reqwest`, `rustls`): `client() -> reqwest::Client` (installs the ring provider, 30 s timeout, `stint/<version>` user agent, no redirects), `network_error(service, &reqwest::Error)`, `parse_json(service, status, text)`, `retry_after(&HeaderMap) -> Option<SignedDuration>` (seconds or HTTP date), `rate_limited(service, &HeaderMap)`, `api_base(server, suffix) -> Option<Url>`, `UNENCRYPTED_WARNING`, `is_plain_http(&Url)` and `unencrypted_warnings(Option<&Url>)` (plain `http://` to a host that is not this computer).
- Alternative: a separate `tt-provider-http` crate. Rejected for now: one more crate for ~100 lines; the feature keeps `reqwest` out of core for builds without providers (core tests).

### Activities from the cached catalog

- `catalog::effective_capabilities(caps, &catalog)`: `activities` stays true only if the catalog has an active activity or `required_fields` contains `Activity`. The worker applies it in `provider_capabilities` for the current account (local-only mode keeps everything). Validation (`timer::check_start`) uses the same value. A start whose activity only the catalog hides (start again, a form filled before a refresh) leaves the activity out instead of failing; an edit keeps an activity the entry already had.
- Toggl can then drop its `tasks` flag and report `activities: true`.

### Credential warnings in the connect flow

- `ProviderInfo` gets `credential_warnings: CredentialCheck`, a `fn(&Credentials) -> Vec<String>` newtype (pure, no network; default: none; `PartialEq` compares addresses). The app registers a provider crate's check with `ProviderRegistry::with_check(kind, check)`. The connect flow recomputes it on every field change and shows the warnings under the fields.
- Kimai and solidtime return `UNENCRYPTED_WARNING` for a plain-http server that is not this computer. Both repeat it in `Identity::warnings`, which the dialog keeps next to the picked organization's warnings, so it is still shown next to Finish.
- Alternative: a `Provider::credential_warnings` trait method. Rejected: the flow would build a provider (and HTTP client) per keystroke.
- Alternative: a flag on `CredentialField`. Rejected: every provider builds `CredentialField` literals, so the Toggl and Jibble crates would stop compiling.

## Risks / Trade-offs

- [An entry edited while its uncertain create is still queued no longer matches the lost first attempt] → the provider's lookup compares with the current entry and creates a duplicate in that rare case; the old copy shows up on the next pull as a foreign entry. Recorded, not handled.
- [A sync-mode change drops an unsent create with an unknown outcome] → the possibly created remote entry is not deleted; same rare case, same pull behavior.
- [`Network` also covers connect failures that never reached the server] → one extra lookup request; harmless.
- [A clock jump makes `delayed_until` look far in the future] → the delay is at most what the provider asked for (≤ 24 h), measured from the injected clock; switching the account or restarting clears it.
- [The rate-limit delay lives in memory] → after a restart during a limit only the deferred queue rows wait; the first pull or catalog request gets the 429 again and restores the delay.

## Migration Plan

Migration 0002 only adds a column with a default; older rows read as "outcome known". No rollback path beyond the existing "newer schema" refusal.
