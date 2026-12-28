//! App identity in `Cargo.toml` matches the code and the packaging files, and
//! every packaged file exists.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use tt_app::ui::{APP_NAME, SHORT_NAME};
use tt_core::dirs::{APP_ID, AppDirs};
use tt_core::os::Os;
use tt_platform::keychain::ANDROID_FILE;

static METADATA: LazyLock<toml::Value> = LazyLock::new(|| {
    let manifest: toml::Table = include_str!("../Cargo.toml").parse().unwrap();
    manifest["package"]["metadata"].clone()
});

fn repo_path(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn repo_file(path: &str) -> String {
    std::fs::read_to_string(repo_path(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

#[test]
fn identity_matches_code() {
    let app = &METADATA["app"];
    assert_eq!(app["id"].as_str(), Some(APP_ID));
    assert_eq!(app["name"].as_str(), Some(APP_NAME));
    assert_eq!(app["short-name"].as_str(), Some(SHORT_NAME));
    assert_eq!(METADATA["deb"]["name"].as_str(), Some(SHORT_NAME));
    assert_eq!(METADATA["generate-rpm"]["name"].as_str(), Some(SHORT_NAME));
    for key in ["ProductName", "FileDescription"] {
        assert_eq!(
            METADATA["winresource"][key].as_str(),
            Some(APP_NAME),
            "{key}"
        );
    }
}

/// `build.rs` embeds `stint.ico` in the exe: Start-menu shortcuts that point at the exe
/// (Scoop) take its icon from there. Each `.ico` image is stored as a resource verbatim.
#[cfg(windows)]
#[test]
fn windows_exe_embeds_icon() {
    let ico = std::fs::read(repo_path("packaging/icons/stint.ico")).unwrap();
    let exe = std::fs::read(env!("CARGO_BIN_EXE_stint")).unwrap();
    let u32_at = |at: usize| u32::from_le_bytes(ico[at..at + 4].try_into().unwrap()) as usize;
    // ICONDIR (6 bytes), then 16-byte entries with the image size at +8 and offset at +12.
    let count = usize::from(u16::from_le_bytes([ico[4], ico[5]]));
    assert!(count > 0, "empty stint.ico");
    for i in 0..count {
        let entry = 6 + 16 * i;
        let image = &ico[u32_at(entry + 12)..][..u32_at(entry + 8)];
        assert!(
            memchr::memmem::find(&exe, image).is_some(),
            "stint.exe lacks icon image {i}"
        );
    }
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

/// Both take the version from the workspace when they are built.
#[test]
fn mobile_projects_use_identity() {
    let short_name = "Stint";
    assert!(APP_NAME.starts_with(short_name));
    for (path, needles) in [
        (
            "mobile/ios/project.yml",
            vec![
                format!("PRODUCT_BUNDLE_IDENTIFIER: {APP_ID}"),
                format!("CFBundleDisplayName: {short_name}"),
                "MARKETING_VERSION: ${STINT_VERSION}".to_owned(),
                format!("- $(AppIdentifierPrefix){APP_ID}"),
                "NSLocalNetworkUsageDescription: ".to_owned(),
                "iOS: \"15.0\"".to_owned(),
            ],
        ),
        (
            "mobile/ios/build.sh",
            vec!["STINT_VERSION=\"$APP_NUMERIC_VERSION\" xcodegen".to_owned()],
        ),
        (
            "mobile/android/build.sh",
            vec!["-PstintVersion=\"$APP_VERSION\"".to_owned()],
        ),
        (
            "mobile/android/app/build.gradle.kts",
            vec![
                format!("applicationId = \"{APP_ID}\""),
                "versionName = providers.gradleProperty(\"stintVersion\")".to_owned(),
                "minSdk = 26".to_owned(),
            ],
        ),
        (
            "mobile/android/app/src/main/AndroidManifest.xml",
            vec![
                format!("android:label=\"{short_name}\""),
                "android:value=\"tt_mobile\"".to_owned(),
                "android.permission.INTERNET".to_owned(),
                "android:fullBackupContent=\"@xml/backup_rules\"".to_owned(),
                "android:dataExtractionRules=\"@xml/data_extraction_rules\"".to_owned(),
                // A tap on a notification must not start a second activity.
                "android:launchMode=\"singleTask\"".to_owned(),
                "android:name=\".Notices\"".to_owned(),
            ],
        ),
    ] {
        let file = repo_file(path);
        for needle in needles {
            assert!(file.contains(&needle), "{path} lacks {needle}");
        }
    }
}

/// Rust finds the receiver by name.
#[test]
fn android_receiver_has_the_name_rust_uses() {
    let class = "io.soylent.stint.Notices";
    let rust = repo_file("crates/tt-platform/src/notify/android.rs");
    assert!(rust.contains(&format!("\"{class}\"")));
    let (package, name) = class.rsplit_once('.').unwrap();
    assert_eq!(package, APP_ID);
    let java = format!(
        "mobile/android/app/src/main/java/{}/{name}.java",
        package.replace('.', "/")
    );
    assert!(repo_file(&java).contains(&format!("package {package};")));
}

#[test]
fn android_backups_leave_out_secrets_and_phone_state() {
    let excludes = [
        format!("<exclude domain=\"sharedpref\" path=\"{ANDROID_FILE}.xml\" />"),
        format!(
            "<exclude domain=\"file\" path=\"{}\" />",
            AppDirs::from_base(Os::Android, Path::new(""), Path::new(""))
                .phone_state_file()
                .display()
                .to_string()
                .replace('\\', "/")
        ),
    ];
    let xml = "mobile/android/app/src/main/res/xml";
    let old = repo_file(&format!("{xml}/backup_rules.xml"));
    for exclude in &excludes {
        assert_eq!(old.matches(exclude).count(), 1, "{exclude}");
    }
    let new = repo_file(&format!("{xml}/data_extraction_rules.xml"));
    for section in ["cloud-backup", "device-transfer"] {
        let rules = new.split(&format!("<{section}>")).nth(1).unwrap();
        let rules = rules.split(&format!("</{section}>")).next().unwrap();
        for exclude in &excludes {
            assert!(rules.contains(exclude), "{section}: {exclude}");
        }
    }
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
