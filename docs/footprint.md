# Footprint

Targets (desired values, not hard limits; from `openspec/config.yaml`): release binary ~20 MB; RSS ~100 MB with the main window open and ~50 MB with no window, each measured 10 s after reaching that state; ~0 % CPU when idle (warning at 0.5 % of one core).

Measure with:

```bash
cargo xtask footprint
```

It builds the release binary and launches it with a throwaway profile (`STINT_PROFILE_DIR`) in the background (`STINT_BACKGROUND=1`). It samples RSS after 10 s, idle CPU over 60 s with the window open, closes the window through the single-instance socket, and samples RSS again 10 s later. A missed target prints a warning; the tool still exits 0.

On macOS it also prints the physical footprint (Activity Monitor's "Memory"). macOS RSS counts shared AppKit/system-framework pages that any Cocoa app maps, so the footprint is the better measure of the app's own memory there.

## Release profile

`lto = "thin"`, `codegen-units = 1`, `strip = true`, `opt-level = 3`.

| opt-level | macOS x86_64 binary |
|---|---|
| `"s"` | 5,014,040 B |
| `3` | 5,089,200 B |

The difference is 1.5 %. `3` is used because the software renderer runs on the CPU.

## Renderer: tiny-skia vs wgpu (task 4.4)

Measured with iced 0.14. The app now uses iced's git version, where `vello-cpu` replaces tiny-skia; these numbers were not repeated. One macOS x86_64 comparison on 2026-12-27: binary 15.0 MB (14.1 MB with tiny-skia), RSS with the window open 62.6 MB (62.1 MB), no idle CPU use.

macOS 26.7, Intel Core i5-1038NG7 (MacBook Pro 13" 2020, Iris Plus), main window 480×360 at 2× scale, release builds. The wgpu build is `--features wgpu`: wgpu with tiny-skia as fallback; `ICED_BACKEND=tiny-skia|wgpu` forces one at run time.

| Renderer | Binary | RSS, window open | RSS, no window | Footprint, window open | Footprint, no window | Idle CPU |
|---|---|---|---|---|---|---|
| tiny-skia (shipped) | 4.9 MB | 52.4 MB | 52.4 MB | 18.6 MB | 18.5 MB | 0.00 % |
| wgpu | 8.5 MB | 56.5 MB | 46.4 MB | 35.0 MB | 17.7 MB | 0.00 % |

tiny-skia full-redraw time (headless, includes pixel readback; `cargo test --release -p tt-app --test render_bench -- --ignored --nocapture`):

| Window | Median | Max |
|---|---|---|
| 480×360 @2× | 2.5 ms | 7.3 ms |
| 1920×1080 @2× (4K) | 35.9 ms | 71.1 ms |

Result: tiny-skia stays. Its binary is 3.6 MB smaller and its own memory with the window open is half of wgpu's. The small main window redraws well within a 60 Hz frame. A full-screen 4K window would take ~36 ms per full redraw. iced only redraws on change, so this matters only for future views that animate at full screen size. Revisit wgpu if that happens. wgpu frame time was not measured: there is no headless harness for it.

## Baselines and missed targets

| OS | Binary | RSS, window open | RSS, no window | Idle CPU | Missed targets |
|---|---|---|---|---|---|
| macOS 26.7 x86_64 | 4.9 MB | 52.4 MB | 52.4 MB | 0.00 % | RSS with no window: 52.4 MB vs ~50 MB. Shared system frameworks make up ~34 MB of it; the footprint is 18.5 MB. |
| Windows 11 x64 | — | — | — | — | not measured yet |
| Linux x86_64 | — | — | — | — | not measured yet |

## Idle wakeups with the tray (add-menu-bar)

macOS 26.7, release build, background launch, sampled with `top -l 2 -s 30 -stats pid,cpu,idlew` after 10 s:

| Build | State | Idle wakeups / 30 s | CPU |
|---|---|---|---|
| Before the tray (e0891c7) | window open | 0 | 0.0 % |
| With the tray | window open | 0 | 0.0 % |
| With the tray | no window (menu bar only) | 0 | 0.0 % |

The tray adds no timers: menu and click events arrive through event handlers and the menu changes only with core state. Windows (`powercfg /energy`) and Linux (`powertop`) are not measured yet.

## Tray status ticking (add-tray-status)

macOS 26.7 (Intel), release build, no window, a running entry, `top -l 3 -s 30` after 10 s:

| Status text | Ticks | CPU |
|---|---|---|
| Not tracking | none | 0.0 % |
| `HH:MM:SS` (default) | 1/s | 1.5 % — **misses the 0.5 % target** |
| `HH:MM` ("Show seconds" off) | 1/min | 0.0 % |
| Off ("Show time in menu bar" off; tooltip only) | 1/min | 0.0 % |

`sample` shows the per-second cost is AppKit redrawing the status item and its Control Center snapshot after each title change; Stint's own work per tick is a few percent of it. Turning seconds off removes it. Windows and Linux are not measured yet.

## History list (change 7, task 2.6)

macOS 26.7, Intel Core i5-1038NG7, release build, main window open (520×560), measured 12 s after launch with `STINT_BACKGROUND=1` and a throwaway profile. Entries were inserted straight into the database, all within the first 14-day page, so every row is built at once.

| Entries loaded | RSS | Footprint |
|---|---|---|
| 0 | 44 MB | 20 MB |
| 1,000 (the row cap) | 85 MB | 48 MB |
| 5,000 | 181 MB | 161 MB |

Memory grows by roughly 28 KB per loaded row. At the 1,000-row cap the window stays under the ~100 MB target. 5,000 rows on one page (about 350 entries a day) is far beyond normal use. Scrolling past the cap keeps growing until the user scrolls back to the top, where the oldest pages are dropped. If that turns out to matter, the next step is a virtualized list that builds only the visible rows.
