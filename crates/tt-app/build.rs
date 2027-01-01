//! On Windows, embeds the app icon and version info in `stint.exe`, so shortcuts that
//! point at the exe (Scoop's Start-menu entry, pinned taskbar items, Explorer) show it.
//! Everywhere, embeds the public key for updates.

const ICON: &str = "../../packaging/icons/stint.ico";

/// Checks updates; see docs/release.md.
const UPDATE_KEY: &str = "../../packaging/update-signing.pub";

fn main() {
    embed_update_key();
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

/// `STINT_UPDATE_KEY`: the key line of the minisign public key file. Without
/// the file it is empty and the app offers no updates.
fn embed_update_key() {
    let file = std::path::Path::new(UPDATE_KEY);
    // Watching a missing file would rebuild the app every time.
    let watch = if file.exists() {
        file
    } else {
        file.parent().unwrap()
    };
    println!("cargo::rerun-if-changed={}", watch.display());
    let key = match std::fs::read_to_string(file) {
        Ok(text) => {
            let key = text.lines().last().unwrap_or_default().trim().to_owned();
            if let Err(e) = minisign_verify::PublicKey::from_base64(&key) {
                panic!("{UPDATE_KEY} is not a minisign public key: {e}");
            }
            key
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => panic!("{UPDATE_KEY}: {e}"),
    };
    println!("cargo::rustc-env=STINT_UPDATE_KEY={key}");
}
