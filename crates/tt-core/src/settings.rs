//! User settings persisted as TOML.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::month::WorkDay;
use crate::update::Version;

/// Non-secret user settings. Missing keys take their default; unknown keys are ignored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[allow(clippy::struct_excessive_bools)] // independent switches
pub struct Settings {
    /// Register the app with the OS login items.
    pub start_at_login: bool,
    #[serde(deserialize_with = "lenient")]
    pub theme: ThemePreference,
    /// The first-run welcome dialog was answered or closed.
    pub onboarding_done: bool,
    /// macOS: no Dock icon while no window is open.
    pub menu_bar_only: bool,
    /// Elapsed time next to the tray icon (macOS menu bar, Linux label).
    pub show_time: bool,
    /// `HH:MM:SS` instead of `HH:MM` in that text.
    pub show_seconds: bool,
    /// `<project> · <elapsed>` in that text.
    pub show_project: bool,
    /// Break controls, idle time as break and Pomodoro breaks as provider
    /// breaks (imported breaks show either way).
    pub use_breaks: bool,
    /// Desktop: look for a new version once a day.
    pub auto_update_check: bool,
    /// Not offered by automatic checks.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(deserialize_with = "lenient")]
    pub skipped_version: Option<Version>,
    pub idle: crate::idle::IdleSettings,
    pub pomodoro: crate::pomodoro::PomodoroSettings,
    pub experimental: ExperimentalSettings,
}

/// `[experimental]` in the settings file: features that are off until
/// switched on there; the app does not mention them otherwise.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExperimentalSettings {
    /// Full working days and today's goal in the month summary.
    #[serde(deserialize_with = "lenient")]
    pub this_month_goal: bool,
    /// Length of a working day, for the goal.
    #[serde(deserialize_with = "lenient")]
    pub work_day_hours: WorkDay,
}

impl ExperimentalSettings {
    /// The working day to plan with; `None` while the goal is off.
    pub fn goal(&self) -> Option<WorkDay> {
        self.this_month_goal.then_some(self.work_day_hours)
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            start_at_login: false,
            theme: ThemePreference::default(),
            onboarding_done: false,
            menu_bar_only: true,
            show_time: true,
            show_seconds: true,
            show_project: false,
            use_breaks: false,
            auto_update_check: true,
            skipped_version: None,
            idle: crate::idle::IdleSettings::default(),
            pomodoro: crate::pomodoro::PomodoroSettings::default(),
            experimental: ExperimentalSettings::default(),
        }
    }
}

/// Window theme. Unknown values in the file fall back to [`ThemePreference::System`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    /// Follow the OS light/dark mode.
    #[default]
    System,
    Light,
    Dark,
}

impl ThemePreference {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];
}

/// A value this build cannot read (unknown name, wrong type) takes its
/// default instead of making the whole file corrupt.
pub(crate) fn lenient<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    Ok(toml::Value::deserialize(d)?.try_into().unwrap_or_default())
}

impl std::fmt::Display for ThemePreference {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        })
    }
}

/// Loads and saves [`Settings`] at a fixed path.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Loads the settings. A missing or unreadable file yields defaults; a file that
    /// fails to parse is renamed to `settings.toml.corrupt-<unix seconds>` first.
    pub fn load(&self) -> Settings {
        let Some(bytes) = read_if_present(&self.path) else {
            return Settings::default();
        };
        let parsed = std::str::from_utf8(&bytes)
            .map_err(|e| e.to_string())
            .and_then(|text| toml::from_str(text).map_err(|e| e.to_string()));
        match parsed {
            Ok(settings) => settings,
            Err(e) => {
                let backup = self.quarantine();
                tracing::warn!(
                    path = %self.path.display(),
                    backup = ?backup.as_ref().map(|p| p.display().to_string()),
                    error = %e,
                    "settings file is corrupt, using defaults"
                );
                Settings::default()
            }
        }
    }

    /// Writes the settings atomically.
    pub fn save(&self, settings: &Settings) -> io::Result<()> {
        let text = toml::to_string_pretty(settings).map_err(io::Error::other)?;
        write_atomic(&self.path, text.as_bytes())
    }

    fn quarantine(&self) -> Option<PathBuf> {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let mut name = self.path.file_name()?.to_os_string();
        name.push(format!(".corrupt-{secs}"));
        let backup = self.path.with_file_name(name);
        std::fs::rename(&self.path, &backup).ok()?;
        Some(backup)
    }
}

/// The file's bytes; `None` without the file, or, with a warning, when it
/// cannot be read.
pub(crate) fn read_if_present(path: &Path) -> Option<Vec<u8>> {
    match std::fs::read(path) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => {
            tracing::warn!(path = %path.display(), error = %e, "cannot read the file, using defaults");
            None
        }
    }
}

/// Writes a file so that it is always complete: a temp file in the same
/// directory is fully written and synced, then renamed over `path`.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("the path has no parent directory"))?;
    std::fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::idle::{AtEvent, AwayAction, OnReturn};

    fn store() -> (tempfile::TempDir, SettingsStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::new(dir.path().join("config").join("settings.toml"));
        (dir, store)
    }

    fn write_raw(store: &SettingsStore, text: &str) {
        std::fs::create_dir_all(store.path().parent().unwrap()).unwrap();
        std::fs::write(store.path(), text).unwrap();
    }

    fn files(dir: &Path) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn missing_file_yields_defaults_and_creates_nothing() {
        let (_dir, store) = store();
        assert_eq!(store.load(), Settings::default());
        assert!(!store.path().exists());
    }

    #[test]
    fn missing_key_takes_default() {
        let (_dir, store) = store();
        write_raw(&store, "");
        assert_eq!(store.load(), Settings::default());
        assert!(
            Settings::default().menu_bar_only,
            "menu bar only is on by default"
        );
        write_raw(&store, "start_at_login = true\n");
        let loaded = store.load();
        assert!(loaded.menu_bar_only);
        assert!(loaded.show_time && loaded.show_seconds && !loaded.show_project);
        assert!(!loaded.use_breaks, "breaks are off by default");
        assert!(loaded.auto_update_check, "on by default");
        assert!(!loaded.idle.record_as_break);
        assert_eq!(
            loaded.pomodoro,
            crate::pomodoro::PomodoroSettings::default()
        );
        assert!(!loaded.pomodoro.enabled, "Pomodoro is off by default");
    }

    #[test]
    fn unknown_key_is_ignored() {
        let (_dir, store) = store();
        write_raw(&store, "future_option = 3\nstart_at_login = true\n");
        assert!(store.load().start_at_login);
    }

    #[test]
    fn save_then_load_round_trips() {
        let (_dir, store) = store();
        let settings = Settings {
            start_at_login: true,
            theme: ThemePreference::Dark,
            onboarding_done: true,
            menu_bar_only: false,
            show_time: false,
            show_seconds: false,
            show_project: true,
            use_breaks: true,
            auto_update_check: false,
            skipped_version: Some("26.12.1-rc2".parse().unwrap()),
            idle: crate::idle::IdleSettings {
                threshold_minutes: 12,
                record_as_break: true,
                inactivity: AwayAction::new(AtEvent::Stop, OnReturn::Continue),
                sleep: AwayAction::new(AtEvent::Stop, OnReturn::Nothing),
                lock: AwayAction::new(AtEvent::Nothing, OnReturn::Continue),
            },
            pomodoro: crate::pomodoro::PomodoroSettings {
                enabled: true,
                work_minutes: 50,
                short_break_minutes: 10,
                long_break_minutes: 30,
                long_break_every: 3,
                break_behavior: crate::pomodoro::BreakBehavior::RecordAsBreak,
            },
            experimental: ExperimentalSettings {
                this_month_goal: true,
                work_day_hours: WorkDay(450),
            },
        };
        store.save(&settings).unwrap();
        assert_eq!(store.load(), settings);
    }

    #[test]
    fn goal_is_off_unless_switched_on_in_the_file() {
        let (_dir, store) = store();
        assert_eq!(Settings::default().experimental.goal(), None);
        write_raw(&store, "[experimental]\nwork_day_hours = 6\n");
        assert_eq!(store.load().experimental.goal(), None, "only a length");
        write_raw(&store, "[experimental]\nthis_month_goal = true\n");
        assert_eq!(store.load().experimental.goal(), Some(WorkDay(480)));
        write_raw(
            &store,
            "[experimental]\nthis_month_goal = true\nwork_day_hours = 6\n",
        );
        assert_eq!(store.load().experimental.goal(), Some(WorkDay(360)));
        write_raw(
            &store,
            "start_at_login = true\n[experimental]\nthis_month_goal = \"on\"\nwork_day_hours = \"long\"\n",
        );
        let loaded = store.load();
        assert_eq!(
            loaded.experimental,
            ExperimentalSettings::default(),
            "unreadable"
        );
        assert!(loaded.start_at_login, "the rest is kept");
    }

    #[test]
    fn working_day_is_kept_in_hours() {
        let (_dir, store) = store();
        let hours = |text: &str| {
            write_raw(
                &store,
                &format!("[experimental]\nwork_day_hours = {text}\n"),
            );
            store.load().experimental.work_day_hours
        };
        for (text, minutes) in [
            ("8", 480),
            ("8.0", 480),
            ("7.5", 450),
            ("0.25", 15),
            ("24", 1440),
        ] {
            assert_eq!(hours(text), WorkDay(minutes), "{text}");
        }
        for text in ["0", "-1", "24.5", "480", "nan", "inf"] {
            assert_eq!(hours(text), WorkDay::default(), "{text}: unusable");
        }
        for (minutes, text) in [(480, "8"), (450, "7.5"), (440, "7.333333333333333")] {
            let mut settings = Settings::default();
            settings.experimental.work_day_hours = WorkDay(minutes);
            store.save(&settings).unwrap();
            let saved = std::fs::read_to_string(store.path()).unwrap();
            assert!(
                saved.ends_with(&format!("work_day_hours = {text}\n")),
                "{saved}"
            );
            assert_eq!(store.load(), settings);
        }
    }

    #[test]
    fn earlier_idle_actions_load_converted_and_save_in_the_new_form() {
        let (_dir, store) = store();
        write_raw(
            &store,
            "[idle]\nthreshold_minutes = 10\ninactivity = \"pause\"\nsleep = \"notify\"\nlock = \"stop\"\nrecord_as_break = true\n",
        );
        let loaded = store.load();
        let idle = loaded.idle;
        assert_eq!(idle.threshold_minutes, 10);
        assert!(idle.record_as_break);
        assert_eq!(
            idle.inactivity,
            AwayAction::new(AtEvent::Stop, OnReturn::Continue)
        );
        assert_eq!(idle.sleep, AwayAction::new(AtEvent::Nothing, OnReturn::Ask));
        assert_eq!(idle.lock, AwayAction::new(AtEvent::Stop, OnReturn::Nothing));
        store.save(&loaded).unwrap();
        let text = std::fs::read_to_string(store.path()).unwrap();
        assert!(!text.contains("\"pause\""), "{text}");
        assert_eq!(store.load(), loaded);
    }

    #[test]
    fn save_leaves_complete_file_and_no_temp_file() {
        let (_dir, store) = store();
        store.save(&Settings::default()).unwrap();
        store
            .save(&Settings {
                start_at_login: true,
                ..Settings::default()
            })
            .unwrap();
        let dir = store.path().parent().unwrap();
        assert_eq!(files(dir), ["settings.toml"]);
        let text = std::fs::read_to_string(store.path()).unwrap();
        assert_eq!(
            text,
            "start_at_login = true\ntheme = \"system\"\nonboarding_done = false\nmenu_bar_only = true\nshow_time = true\nshow_seconds = true\nshow_project = false\nuse_breaks = false\nauto_update_check = true\n\n[idle]\nthreshold_minutes = 5\nrecord_as_break = false\n\n[idle.inactivity]\nat_event = \"nothing\"\non_return = \"ask\"\n\n[idle.sleep]\nat_event = \"stop\"\non_return = \"ask\"\n\n[idle.lock]\nat_event = \"stop\"\non_return = \"ask\"\n\n[pomodoro]\nenabled = false\nwork_minutes = 25\nshort_break_minutes = 5\nlong_break_minutes = 15\nlong_break_every = 4\nbreak_behavior = \"keep_tracking\"\n\n[experimental]\nthis_month_goal = false\nwork_day_hours = 8\n"
        );
    }

    #[test]
    fn corrupt_file_is_kept_aside_and_defaults_used() {
        let (_dir, store) = store();
        write_raw(&store, "start_at_login = [not toml");
        let dir = store.path().parent().unwrap();

        assert_eq!(store.load(), Settings::default());

        let names = files(dir);
        assert_eq!(names.len(), 1, "{names:?}");
        assert!(names[0].starts_with("settings.toml.corrupt-"), "{names:?}");
        let kept = std::fs::read_to_string(dir.join(&names[0])).unwrap();
        assert_eq!(kept, "start_at_login = [not toml");
    }

    #[test]
    fn wrong_type_counts_as_corrupt() {
        let (_dir, store) = store();
        write_raw(&store, "start_at_login = \"yes\"");
        assert_eq!(store.load(), Settings::default());
        assert!(!store.path().exists());
    }

    #[test]
    fn theme_defaults_to_system() {
        assert_eq!(Settings::default().theme, ThemePreference::System);
    }

    #[test]
    fn theme_values_load() {
        let (_dir, store) = store();
        for (raw, expected) in [
            ("light", ThemePreference::Light),
            ("dark", ThemePreference::Dark),
            ("system", ThemePreference::System),
            ("sepia", ThemePreference::System),
        ] {
            write_raw(&store, &format!("theme = \"{raw}\""));
            assert_eq!(store.load().theme, expected, "{raw}");
        }
    }

    #[test]
    fn non_string_theme_keeps_other_settings() {
        let (_dir, store) = store();
        write_raw(&store, "start_at_login = true\ntheme = 1\n");
        let settings = store.load();
        assert!(settings.start_at_login);
        assert_eq!(settings.theme, ThemePreference::System);
    }

    #[test]
    fn non_utf8_file_is_kept_aside() {
        let (_dir, store) = store();
        std::fs::create_dir_all(store.path().parent().unwrap()).unwrap();
        std::fs::write(store.path(), [0xff, 0xfe, 0x00]).unwrap();
        assert_eq!(store.load(), Settings::default());
        let names = files(store.path().parent().unwrap());
        assert!(names[0].starts_with("settings.toml.corrupt-"), "{names:?}");
    }
}
