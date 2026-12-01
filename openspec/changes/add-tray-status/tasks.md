# Tasks

## 1. Status derivation

- [ ] 1.1 Add `TrayStatus` and `derive(snapshot, now, settings)` in `tt-app`; verify with unit tests for not tracking, running, paused, break, `HH:MM:SS` vs `HH:MM` formatting (zero padding, >99 h), project truncation and sync-error badge
- [ ] 1.2 Add settings "Show time in menu bar" (default on), "Show seconds" (default on) and "Show project name" (default off) to the settings view; verify toggles persist across restart; settings unit test for defaults and round-trip

## 2. Rendering

- [ ] 2.1 Extend the `Tray` trait with `set_status` and skip identical updates; verify with a unit test using a recording fake tray that repeated identical statuses produce one call
- [ ] 2.2 Implement macOS rendering (template icon variants + attributed `NSStatusItem` title with monospaced digits); verify manually in light and dark menu bars that the item width stays constant while seconds tick; unit-test the `TrayStatus` → status-item calls mapping with a recording fake (icon variant, title, no call on identical status)
- [ ] 2.3 Implement Windows rendering (icon variants + tooltip); verify manually that the tooltip matches the spec format; unit-test the `TrayStatus` → icon/tooltip mapping with a recording fake
- [ ] 2.4 Implement Linux rendering via ksni (icon, tooltip, `title`/label); verify on KDE that tooltip and label update; unit-test the `TrayStatus` → ksni properties mapping, including label only when the host supports it
- [ ] 2.5 Add icon variants (not tracking, running, paused, break, each with and without error badge) under `packaging/icons/`; verify all files are referenced by the adapters; unit-test that every state × badge combination resolves to an embedded asset

## 3. Refresh cadence

- [ ] 3.1 Implement the start-aligned ticker (1 s when seconds are visible, 60 s otherwise), armed only while running; verify with fake-clock unit tests that ticks land on second/minute boundaries and none fire while not tracking or paused
- [ ] 3.2 Re-arm the ticker on every state snapshot and on wake/clock-change events; verify with a fake-clock test that jumps 30 minutes
- [ ] 3.3 Measure idle wakeups with the window closed while not tracking and while tracking; confirm ~1/s with seconds visible, ~1/min otherwise, CPU < 0.5% while ticking, and record the numbers in the PR
