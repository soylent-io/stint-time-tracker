//! Platform directories for settings and data.

use std::path::{Path, PathBuf};

use crate::os::Os;

/// Reverse-DNS application id.
pub const APP_ID: &str = "io.soylent.stint";
const ORG: &str = "soylent";
const APP: &str = "stint";

/// Directories the application reads and writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppDirs {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    /// For downloaded updates; on Windows not in the roaming profile.
    pub updates_dir: PathBuf,
}

impl AppDirs {
    /// Resolves the directories for the current user from the OS base directories.
    pub fn system() -> Option<Self> {
        let base = directories::BaseDirs::new()?;
        let dirs = Self::from_base(Os::current(), base.config_dir(), base.data_dir());
        let local = Self::from_base(Os::current(), base.config_dir(), base.data_local_dir());
        Some(Self {
            updates_dir: local.updates_dir,
            ..dirs
        })
    }

    /// Builds the app directories from the OS base config and data directories
    /// (macOS `~/Library/Application Support`, Windows `%APPDATA%`,
    /// Linux `$XDG_CONFIG_HOME` / `$XDG_DATA_HOME`). iOS is laid out like macOS
    /// and Android like Linux, inside the app's own storage.
    ///
    /// Matches the layout of `directories::ProjectDirs::from("io", ORG, APP)`.
    pub fn from_base(os: Os, config_base: &Path, data_base: &Path) -> Self {
        let (config_dir, data_dir) = match os {
            Os::MacOs | Os::Ios => (config_base.join(APP_ID), data_base.join(APP_ID)),
            Os::Windows => (
                config_base.join(ORG).join(APP).join("config"),
                data_base.join(ORG).join(APP).join("data"),
            ),
            Os::Linux | Os::Android => (config_base.join(APP), data_base.join(APP)),
        };
        Self::new(config_dir, data_dir)
    }

    /// Directories inside a single profile directory (`config/`, `data/`).
    pub fn in_profile(dir: &Path) -> Self {
        Self::new(dir.join("config"), dir.join("data"))
    }

    fn new(config_dir: PathBuf, data_dir: PathBuf) -> Self {
        Self {
            updates_dir: data_dir.join("updates"),
            config_dir,
            data_dir,
        }
    }

    pub fn settings_file(&self) -> PathBuf {
        self.config_dir.join("settings.toml")
    }

    /// The local SQLite store.
    pub fn database_file(&self) -> PathBuf {
        self.data_dir.join("stint.db")
    }

    /// Mobile: what a phone app keeps while the system may end it.
    pub fn phone_state_file(&self) -> PathBuf {
        self.data_dir.join("phone.json")
    }

    pub fn log_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_layout() {
        let base = Path::new("/Users/a/Library/Application Support");
        let dirs = AppDirs::from_base(Os::MacOs, base, base);
        assert_eq!(
            dirs.settings_file(),
            base.join(APP_ID).join("settings.toml")
        );
        assert_eq!(dirs.log_dir(), base.join(APP_ID).join("logs"));
    }

    #[test]
    fn windows_layout() {
        let base = Path::new(r"C:\Users\a\AppData\Roaming");
        let dirs = AppDirs::from_base(Os::Windows, base, base);
        let app = base.join("soylent").join("stint");
        assert_eq!(
            dirs.settings_file(),
            app.join("config").join("settings.toml")
        );
        assert_eq!(dirs.log_dir(), app.join("data").join("logs"));
    }

    #[test]
    fn linux_layout() {
        let dirs = AppDirs::from_base(
            Os::Linux,
            Path::new("/home/a/.config"),
            Path::new("/home/a/.local/share"),
        );
        assert_eq!(
            dirs.settings_file(),
            Path::new("/home/a/.config/stint/settings.toml")
        );
        assert_eq!(dirs.log_dir(), Path::new("/home/a/.local/share/stint/logs"));
    }

    #[test]
    fn mobile_layouts() {
        let base = Path::new("/app");
        let dirs = |os| AppDirs::from_base(os, base, base);
        assert_eq!(dirs(Os::Ios), dirs(Os::MacOs));
        assert_eq!(dirs(Os::Android), dirs(Os::Linux));
        // Android's internal storage is private to the app.
        let files = Path::new("/data/user/0/io.soylent.stint/files");
        let dirs = AppDirs::from_base(Os::Android, files, files);
        assert_eq!(dirs.database_file(), files.join("stint/stint.db"));
        assert_eq!(dirs.settings_file(), files.join("stint/settings.toml"));
    }

    #[test]
    fn system_matches_project_dirs() {
        let Some(dirs) = AppDirs::system() else {
            return; // no home directory in this environment
        };
        let project = directories::ProjectDirs::from("io", ORG, APP).unwrap();
        assert_eq!(dirs.config_dir, project.config_dir());
        assert_eq!(dirs.data_dir, project.data_dir());
        let local = project.data_local_dir().join("updates");
        assert_eq!(dirs.updates_dir, local);
    }
}
