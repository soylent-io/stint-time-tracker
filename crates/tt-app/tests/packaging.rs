//! App identity in `Cargo.toml` matches the code and the packaging files, and
//! every packaged file exists.

use std::path::Path;
use std::sync::LazyLock;

use tt_app::ui::{APP_NAME, SHORT_NAME};
use tt_core::dirs::APP_ID;

static METADATA: LazyLock<toml::Value> = LazyLock::new(|| {
    let manifest: toml::Table = include_str!("../Cargo.toml").parse().unwrap();
    manifest["package"]["metadata"].clone()
});

fn repo_file(path: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

#[test]
fn identity_matches_code() {
    let app = &METADATA["app"];
    assert_eq!(app["id"].as_str(), Some(APP_ID));
    assert_eq!(app["name"].as_str(), Some(APP_NAME));
    assert_eq!(app["short-name"].as_str(), Some(SHORT_NAME));
    assert_eq!(METADATA["deb"]["name"].as_str(), Some(SHORT_NAME));
    assert_eq!(METADATA["generate-rpm"]["name"].as_str(), Some(SHORT_NAME));
}

#[test]
fn linux_files_use_identity() {
    let desktop = repo_file(&format!("packaging/linux/{APP_ID}.desktop"));
    for line in [
        format!("Name={APP_NAME}"),
        format!("Exec={SHORT_NAME}"),
        format!("Icon={APP_ID}"),
    ] {
        assert!(desktop.lines().any(|l| l == line), "missing {line}");
    }
    let metainfo = repo_file(&format!("packaging/linux/{APP_ID}.metainfo.xml"));
    for needle in [
        format!("<id>{APP_ID}</id>"),
        format!("<name>{APP_NAME}</name>"),
        format!("<launchable type=\"desktop-id\">{APP_ID}.desktop</launchable>"),
    ] {
        assert!(metainfo.contains(&needle), "missing {needle}");
    }
}

#[test]
fn macos_and_windows_templates_take_identity_from_cargo() {
    let plist = repo_file("packaging/macos/Info.plist");
    for key in ["@NAME@", "@SHORT_NAME@", "@ID@", "@VERSION@"] {
        assert!(plist.contains(key), "Info.plist lacks {key}");
    }
    let wxs = repo_file("packaging/windows/main.wxs");
    for var in ["Name", "ShortName", "Version", "Binary", "Icon"] {
        assert!(
            wxs.contains(&format!("$(var.{var})")),
            "main.wxs lacks {var}"
        );
    }
    assert!(
        !wxs.contains(&format!("{SHORT_NAME}.exe")),
        "main.wxs hard-codes the exe name"
    );
}

#[test]
fn package_assets_exist() {
    let deb = METADATA["deb"]["assets"].as_array().unwrap().iter();
    let rpm = METADATA["generate-rpm"]["assets"]
        .as_array()
        .unwrap()
        .iter();
    let sources = deb
        .map(|a| a[0].as_str().unwrap())
        .chain(rpm.map(|a| a["source"].as_str().unwrap()))
        .filter(|s| !s.starts_with("target/"));
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    for source in sources {
        // Globs: the directory before the first wildcard must exist.
        let (path, exists): (&str, fn(&Path) -> bool) = match source.split_once('*') {
            Some((dir, _)) => (dir, Path::is_dir),
            None => (source, Path::is_file),
        };
        assert!(exists(&crate_dir.join(path)), "missing {source}");
    }
}
