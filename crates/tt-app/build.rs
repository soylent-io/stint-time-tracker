//! On Windows, embeds the app icon and version info in `stint.exe`, so shortcuts that
//! point at the exe (Scoop's Start-menu entry, pinned taskbar items, Explorer) show it.
//! Everywhere, embeds the public keys for updates.

const ICON: &str = "../../packaging/icons/stint.ico";

/// Checks updates; see docs/release.md.
const UPDATE_KEY: &str = "../../packaging/update-signing.pub";
/// While the key changes: signs the release that brings the new key.
const OLD_UPDATE_KEY: &str = "../../packaging/update-signing-old.pub";

fn main() {
    embed_update_keys();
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

/// `STINT_UPDATE_KEYS`: the key lines of the minisign public key files, with
/// a space between them. Without [`UPDATE_KEY`] it is empty and the app offers
/// no updates.
fn embed_update_keys() {
    // The folder, as watching a missing file would rebuild the app every time.
    println!("cargo::rerun-if-changed=../../packaging");
    // A half-finished key change would ship apps that cannot update.
    let exists = |file| std::path::Path::new(file).exists();
    assert!(
        exists(UPDATE_KEY) || !exists(OLD_UPDATE_KEY),
        "{OLD_UPDATE_KEY} without {UPDATE_KEY}"
    );
    let keys: Vec<_> = update_key(UPDATE_KEY)
        .into_iter()
        .flat_map(|key| [Some(key), update_key(OLD_UPDATE_KEY)])
        .flatten()
        .collect();
    println!("cargo::rustc-env=STINT_UPDATE_KEYS={}", keys.join(" "));
}

fn update_key(file: &str) -> Option<String> {
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => panic!("{file}: {e}"),
    };
    let key = text.lines().last().unwrap_or_default().trim();
    if let Err(e) = minisign_verify::PublicKey::from_base64(key) {
        panic!("{file} is not a minisign public key: {e}");
    }
    Some(key.to_owned())
}
