# Design

## Context

Threading and crate layout follow `openspec/references/architecture.md`. The iced/winit event loop owns the main thread; `tray-icon`/`muda` must be created and driven on that same thread on macOS. `ksni` talks D-Bus and runs its own thread. Requirements are in `specs/tray-menu/spec.md`.

## Goals / Non-Goals

**Goals:**
- One `Tray` abstraction in `tt-platform` with the same menu model on every platform.
- Tray actions go through the existing core command channel; the tray holds no business logic.
- Zero wakeups added while nothing changes.

**Non-Goals:**
- Status text and icon variants (change `add-tray-status`).
- Popover-style window anchored to the icon; the menu plus the normal main window is enough for now.

## Decisions

- **Menu model in core, rendering per platform.** `tt-app` builds a platform-neutral `TrayMenu` (items with ids, labels, enabled/visible, submenus) from the current state snapshot and hands it to the adapter. Alternative: build `muda` menus directly in app code — rejected, Linux would need a second copy.
- **Event delivery on macOS/Windows.** `tray-icon`/`muda` events arrive on global crossbeam receivers. Install `MenuEvent::set_event_handler` / `TrayIconEvent::set_event_handler` forwarding into a `tokio::sync::mpsc` channel; a tray `Subscription::run` stream turns them into `Message`s, which wakes the event loop. No polling timer. Alternative: fixed-interval polling of the global receivers — rejected (idle wakeups).
- **Linux via `ksni`.** Runs its own D-Bus thread; callbacks send commands into the channel; menu updates are pushed with `Handle::update`. Avoids linking GTK (which `tray-icon` needs on Linux). Detect a host by checking `org.kde.StatusNotifierWatcher` on the session bus at startup; if missing, run without tray.
- **Menu-bar-only mode on macOS.** `Info.plist` sets `LSUIElement=true`; at runtime the app switches `NSApplication` activation policy: `Accessory` when the mode is on and no window is open, `Regular` while the main window is open (so Cmd-Tab and the app menu work), back to `Accessory` on close. Setting off → always `Regular`.
- **Window close keeps the app alive** whenever a tray exists; Quit is only in the tray menu (and Cmd-Q on macOS while the window is focused). Without a tray (Linux fallback), closing the window quits.
- **Click behavior.** macOS: any click opens the menu (platform convention). Windows: left-click opens the main window, right-click opens the menu. Linux: `activate` (primary click) opens the window, context menu per host.
- **Recent projects** = last 5 distinct (account, client, project, activity) combinations from the local store, newest first; selecting one starts tracking now with an empty description.
- **Reserved items.** Pomodoro and "Check for updates" exist in the model with `visible=false` until their changes enable them, so later changes do not restructure the menu.

## Risks / Trade-offs

- [GNOME without the AppIndicator extension has no tray] → window fallback plus a Settings hint naming the extension.
- [`tray-icon` must be created on the main thread after `NSApplication` is up] → iced runs `update` on the main thread; create the tray in response to the first message after boot, not in `boot` itself; covered by a startup smoke test on macOS CI.
- [Activation policy flicker when the window opens] → switch policy before showing the window and call `activateIgnoringOtherApps`.
