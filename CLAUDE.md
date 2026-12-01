# Stint

Native Rust desktop time tracker (iced UI, SQLite, Jibble/Clockify providers). Planned with OpenSpec:

- Architecture and shared decisions: `openspec/references/architecture.md`
- Ordered changes with status: `openspec/references/execution-plan.md`
- Project constraints: `openspec/config.yaml`

## Implementation workflow

1. One OpenSpec change per session, in execution-plan order; start a change only when all its dependencies are ✅.
2. Mark the change ⏳ in the execution plan, then implement it with `/opsx:apply <change>`.
3. When all tasks are done, these must pass before review:
   - `cargo fmt --check`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo test --workspace`
4. Run `/simplify`, then re-run the tests.
5. Run `/code-review` on the change's diff. Fix every real finding, re-run the tests, and repeat `/code-review` until it reports no findings. After 3 rounds, stop and report what remains.
6. Archive with `/opsx:archive` and mark the change ✅ in the execution plan.

## Subagent models

For mechanical work, set the Agent tool's `model` to `sonnet`: searching
code, reading files, collecting facts, running read-only commands,
running tests or builds and reporting their results, and mechanical code
edits such as find-and-replace. A fork always runs on the session's
model, so don't fork for mechanical work.
Review work is not mechanical: review agents, such as those of
`/simplify` or `/code-review`, run on the session's model.

## API keys for tests

Secrets live only in `.env` in the **main clone** (git-ignored; template: `.env.example`). Worktree sessions do not copy it: the test helper finds it via `git rev-parse --path-format=absolute --git-common-dir` (its parent directory is the main clone), falling back to a `.env` in the current worktree. Only API spikes and `#[ignore]`d contract tests use these keys (`cargo test -- --ignored`); they skip with a message when keys are missing. Never print, log, commit or copy the values. In CI they come from GitHub Actions secrets, only in the manual contract-test job.

## Testing

Unit tests wherever possible (see "Testing strategy" in `openspec/references/architecture.md`): logic in pure functions or behind traits with fakes; provider APIs via wiremock fixtures, never live services in CI. Manual checks only for OS behavior that cannot be simulated, always alongside a unit test.
