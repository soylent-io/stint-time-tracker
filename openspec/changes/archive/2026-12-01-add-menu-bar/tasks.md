# Tasks

## 1. Tray abstraction

- [x] 1.1 Add `TrayMenu` model (items, ids, labels, enabled/visible, submenus) and `Tray` trait to `tt-platform`; verify with unit tests that building the menu from a running and an idle state snapshot yields the order and enabled flags in `specs/tray-menu/spec.md`
- [x] 1.2 Add recent-projects query (last 5 distinct combinations, newest first) to `tt-core` store; verify with a store unit test over seeded entries including duplicates

## 2. macOS and Windows adapter

- [x] 2.1 Implement the `tray-icon` + `muda` adapter, created on the main thread from the first `update` after the iced event loop starts; verify the app launches with a tray icon on macOS and Windows (manual check, noted in PR); unit-test that tray creation is deferred to the first post-boot message with a fake `Tray`
- [x] 2.2 Forward menu and icon events into the core command channel via event handlers (no polling timer); verify with a test that a synthetic `MenuEvent` for Stop produces a `Stop` command
- [x] 2.3 Implement click behavior (macOS: menu on any click; Windows: left = window, right = menu); verify manually on both platforms and record in the PR checklist; unit-test the per-platform click-routing function (platform × button → action)
- [x] 2.4 Add tray icon assets (macOS template PNG @1x/@2x, Windows `.ico`) under `packaging/icons/`; verify icons render in light and dark menu bars; unit-test that every tray state resolves to an embedded asset (`include_bytes!`)

## 3. Linux adapter

- [x] 3.1 Implement the `ksni` adapter on its own thread with menu updates via `Handle::update`; verify on KDE Plasma that the icon and menu appear and Stop works; unit-test `TrayMenu` → ksni menu conversion (order, enabled, submenus, ids)
- [x] 3.2 Detect `org.kde.StatusNotifierWatcher` at startup; when absent, run windowed, log "no tray host" and expose the state to Settings; verify with a unit test using a fake bus probe and manually on stock GNOME
- [x] 3.3 Document Linux tray requirements (KDE works, GNOME needs the AppIndicator extension) in `docs/linux.md`; verify the doc names the extension and the fallback

## 4. App lifecycle

- [x] 4.1 Wire tray actions: Stop, Start submenu, "Start…", Open window, Settings, Quit; verify with an integration test driving commands against an in-memory provider
- [x] 4.2 Make window close hide instead of quit when a tray exists, quit otherwise; verify both paths with an app-level test using the tray-present flag
- [x] 4.3 Add macOS "Menu bar only" setting (default on), `LSUIElement` in `Info.plist`, and activation-policy switching on window open/close; verify manually that the Dock icon follows the spec scenarios; unit-test the activation-policy decision function (menu-bar-only × window open → Accessory/Regular)
- [x] 4.4 Add hidden Pomodoro and "Check for updates" menu slots; verify the menu snapshot test shows them as not visible
- [x] 4.5 Measure idle wakeups with the window closed (macOS Activity Monitor "Idle Wake Ups", Linux `powertop`) and confirm no increase over the pre-tray baseline; record numbers in the PR
