## MODIFIED Requirements

### Requirement: Rate limit handling
On HTTP 429 the provider SHALL retry with exponential backoff (honouring `Retry-After` when present) up to 30 seconds between attempts, then report a rate limit with the time Clockify asked to wait, so sync is delayed until then without losing the local change.

#### Scenario: Temporary rate limit
- **WHEN** Clockify answers 429 once and then 201
- **THEN** the entry is created and its sync state becomes synced

#### Scenario: Persistent rate limit
- **WHEN** Clockify keeps answering 429 beyond the retry budget
- **THEN** the entry stays locally, its change stays queued, the status bar says sync is delayed by Clockify's rate limit, and the sync engine sends it after the wait Clockify asked for (one minute when it named none)
