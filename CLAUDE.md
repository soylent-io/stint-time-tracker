@AGENTS.md

## Claude Code specifics

- Workflow step 4 is `/simplify`; step 5 is `/code-review` on the change's diff, repeated with fixes until it reports no new real findings (at most 5 rounds, then ask the maintainer whether to continue; rejected findings with a recorded reason don't count again).
- Start each change in a fresh session rather than continuing in a long one. If a session does continue with another change, run `/compact` between changes.
- The coordinating session starts change sessions (one per change, own worktree), merges finished ones into local `main`, and starts the next changes whose dependencies are met.
- The coordinating session never modifies the `lurky-app-sample` clone itself (no edits, commits, git config, remotes, moves or pushes). It tells the Lurky session what to do, or from where to copy files; read-only checks are fine.

## Subagent models

For mechanical work, set the Agent tool's `model` to `sonnet`: searching
code, reading files, collecting facts, running read-only commands,
running tests or builds and reporting their results, and mechanical code
edits such as find-and-replace. A fork always runs on the session's
model, so don't fork for mechanical work.
Review work is not mechanical: review agents, such as those of
`/simplify` or `/code-review`, run on the session's model.
