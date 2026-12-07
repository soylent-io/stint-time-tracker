//! On Windows, embeds the app icon and version info in `stint.exe`, so shortcuts that
//! point at the exe (Scoop's Start-menu entry, pinned taskbar items, Explorer) show it.

const ICON: &str = "../../packaging/icons/stint.ico";

fn main() {
    // Cargo.toml: [package.metadata.winresource] holds the version-info names.
    println!("cargo::rerun-if-changed={ICON}");
    println!("cargo::rerun-if-changed=Cargo.toml");
    // The target OS, not `cfg!(windows)` (the host): Windows exes are also cross-built.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon(ICON)
            .compile()
            .expect("embed Windows resources (needs rc.exe from the Windows SDK, or llvm-rc when cross-building)");
    }
}
