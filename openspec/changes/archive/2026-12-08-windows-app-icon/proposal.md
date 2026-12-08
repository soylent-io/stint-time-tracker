# Proposal

## Why

From pull request 5 (external contributor). On Windows the app icon showed only in the tray. Shortcuts that point at `stint.exe` (Scoop's Start-menu entry, pinned taskbar items, Explorer) showed the generic icon, because the exe had none; only the MSI's own shortcut had one, from its Icon table. Running windows had the generic taskbar icon too: winit registers its window class without an icon, and iced sets at most the small one.

## What Changes

- `crates/tt-app/build.rs` embeds `packaging/icons/stint.ico` (icon resource 1, every size) and version info (ProductName and FileDescription "Stint - Time Tracker", CompanyName soylent.io) with `winresource`, whenever the target is Windows, cross-builds included (they need `llvm-rc` on the build host).
- Each window gets the 32 px app icon at creation (small icon), then, once open, big and small icons loaded from resource 1 at the sizes for the window's DPI (`WM_SETICON`); a DPI change loads them again. Icons are loaded once per size and kept for the process.

## Capabilities

### New Capabilities

_None._

### Modified Capabilities

- `installers`: "Windows installer" adds the exe's embedded icon and version info, and window icons.

## Impact

- `crates/tt-app/build.rs`, `crates/tt-app/Cargo.toml`, `crates/tt-app/src/app.rs`, `crates/tt-platform/src/windows.rs`, `crates/tt-app/tests/packaging.rs`, `scripts/dist.sh` (comment). No effect on Linux or macOS builds.
