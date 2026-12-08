## 1. Exe resources

- [x] 1.1 `build.rs` embeds the icon and version info with `winresource` when the target is Windows
- [x] 1.2 Tests: version-info names equal `APP_NAME`; on Windows every `.ico` image is in `stint.exe`
- [x] 1.3 `scripts/dist.sh` names `llvm-rc` as a Windows cross-build requirement

## 2. Window icons

- [x] 2.1 `tt_platform::windows::set_window_icon`: big and small icons from resource 1 at the window's DPI, loaded once per size (not `LR_SHARED`, which ignores the size)
- [x] 2.2 Set after each window opens and again on a DPI change; 32 px icon at window creation
- [x] 2.3 Tests: each icon kind gets its own size; a rescaled window gets its icon again
