//! Tray / menu bar menu: built from core state, actions parsed back from item ids.

use tt_core::os::Os;
use tt_core::timer::RecentProject;
use tt_core::worker::AppState;
use tt_platform::tray::icons::Asset;
use tt_platform::tray::{MenuItem, TrayMenu, Unavailable};

use crate::ui;

/// What a tray menu item does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Stop,
    /// The recent project with this [`recent_key`].
    StartRecent(u64),
    /// "Start…": the main window with the start form.
    StartForm,
    OpenWindow,
    Settings,
    Quit,
}

const SUMMARY: &str = "summary";
const STOP: &str = "stop";
const START: &str = "start";
const RECENT: &str = "recent:";
const START_FORM: &str = "start-form";
const OPEN: &str = "open";
const SETTINGS: &str = "settings";
const POMODORO: &str = "pomodoro";
const CHECK_UPDATES: &str = "check-updates";
const QUIT: &str = "quit";

impl MenuAction {
    pub fn parse(id: &str) -> Option<Self> {
        Some(match id {
            STOP => Self::Stop,
            START_FORM => Self::StartForm,
            OPEN => Self::OpenWindow,
            SETTINGS => Self::Settings,
            QUIT => Self::Quit,
            _ => Self::StartRecent(u64::from_str_radix(id.strip_prefix(RECENT)?, 16).ok()?),
        })
    }
}

/// Identifies a recent project by its names, so a pick from a menu shown
/// before the list changed still starts what it said.
pub fn recent_key(recent: &RecentProject) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::hash::DefaultHasher::new();
    recent.hash(&mut hasher);
    hasher.finish()
}

pub fn recent_id(recent: &RecentProject) -> String {
    format!("{RECENT}{:016x}", recent_key(recent))
}

/// `Acme / Website / Development`: the names that are set.
pub fn recent_label(recent: &RecentProject) -> String {
    [&recent.client, &recent.project, &recent.activity]
        .into_iter()
        .flatten()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(" / ")
}

/// First menu line: the running entry's project (or activity, or description)
/// and start time, or "Not tracking".
pub fn summary(state: &AppState) -> String {
    let Some(entry) = &state.running else {
        return "Not tracking".to_owned();
    };
    let name = [&entry.project, &entry.activity]
        .into_iter()
        .flatten()
        .map(String::as_str)
        .chain(Some(entry.description.trim()))
        .find(|s| !s.is_empty())
        .unwrap_or("Tracking");
    format!("{name} — since {}", ui::status::local_time(entry.start))
}

/// macOS: a black template glyph the system tints for light and dark menu
/// bars (36 px, drawn at 18 pt). Windows and Linux: the colored app icon.
pub fn icon(os: Os) -> Asset {
    match os {
        Os::MacOs => Asset {
            png: include_bytes!("../../../packaging/icons/tray/tray-template@2x.png"),
            template: true,
        },
        Os::Windows | Os::Linux => Asset {
            png: include_bytes!("../../../packaging/icons/tray/tray.png"),
            template: false,
        },
    }
}

/// The tray menu: summary, Stop, Start ▸ recent projects, Start…, Open window,
/// Settings, Quit. Pomodoro and Check for updates stay hidden until their
/// features exist.
pub fn menu(state: &AppState) -> TrayMenu {
    // The running combination is left out: picking it would only split the entry.
    let running = state.running.as_ref().map(|e| RecentProject {
        client: e.client.clone(),
        project: e.project.clone(),
        activity: e.activity.clone(),
    });
    let mut start_items: Vec<_> = state
        .recent
        .combinations
        .iter()
        .filter(|r| Some(*r) != running.as_ref())
        .map(|r| MenuItem::action(recent_id(r), recent_label(r), true))
        .collect();
    if start_items.is_empty() {
        start_items.push(MenuItem::action("", "No recent projects", false));
    }
    let writable = state.store_error.is_none();
    TrayMenu {
        items: vec![
            MenuItem::action(SUMMARY, summary(state), false),
            MenuItem::action(STOP, "Stop", writable && state.running.is_some()),
            MenuItem::submenu(START, "Start", writable, start_items),
            MenuItem::action(START_FORM, "Start…", true),
            MenuItem::action(POMODORO, "Pomodoro", false).hidden(),
            MenuItem::separator(),
            MenuItem::action(OPEN, "Open window", true),
            MenuItem::action(SETTINGS, "Settings…", true),
            MenuItem::action(CHECK_UPDATES, "Check for updates…", false).hidden(),
            MenuItem::separator(),
            MenuItem::action(QUIT, "Quit", true),
        ],
    }
}

/// macOS activation policy: a Dock icon unless "Menu bar only" is on and no
/// window is open.
pub fn dock_icon_visible(menu_bar_only: bool, any_window: bool) -> bool {
    !menu_bar_only || any_window
}

/// Settings hint when Linux has no tray host.
pub const NO_TRAY_HINT: &str = "No system tray found, so Stint runs as a normal window and quits when it is closed. \
     KDE Plasma shows the tray icon; on GNOME, install the \"AppIndicator and KStatusNotifierItem Support\" extension and restart Stint.";

/// Settings hint when there is no tray icon.
pub fn no_tray_hint(reason: &Unavailable) -> String {
    match reason {
        Unavailable::NoHost(_) => NO_TRAY_HINT.to_owned(),
        Unavailable::Failed(e) => {
            format!(
                "The tray icon could not be shown ({e}), so Stint quits when its window is closed."
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use tt_core::model::TimeEntry;
    use tt_platform::tray::ItemKind;

    use super::*;

    fn labels(menu: &TrayMenu) -> Vec<(&str, bool, bool)> {
        menu.items
            .iter()
            .filter(|i| i.kind != ItemKind::Separator)
            .map(|i| (i.label.as_str(), i.enabled, i.visible))
            .collect()
    }

    fn combo(client: Option<&str>, project: &str) -> RecentProject {
        RecentProject {
            client: client.map(Into::into),
            project: Some(project.into()),
            activity: None,
        }
    }

    #[test]
    fn idle_menu_order_and_flags() {
        let menu = menu(&AppState::default());
        assert_eq!(
            labels(&menu),
            [
                ("Not tracking", false, true),
                ("Stop", false, true),
                ("Start", true, true),
                ("Start…", true, true),
                ("Pomodoro", false, false),
                ("Open window", true, true),
                ("Settings…", true, true),
                ("Check for updates…", false, false),
                ("Quit", true, true),
            ]
        );
        let ItemKind::Submenu(start) = &menu.items[2].kind else {
            panic!("Start is a submenu")
        };
        assert_eq!(start.len(), 1);
        assert!(!start[0].enabled, "placeholder only");
    }

    #[test]
    fn running_menu_shows_entry_and_enables_stop() {
        let start: jiff::Timestamp = "2026-11-02T09:15:00Z".parse().unwrap();
        let mut entry = TimeEntry::started(start);
        entry.project = Some("Website".into());
        let state = AppState {
            running: Some(entry),
            recent: tt_core::worker::Recent {
                combinations: vec![
                    combo(Some("Acme"), "Website"),
                    combo(None, "Website"), // running
                    combo(None, "Docs"),
                ],
                ..Default::default()
            },
            ..AppState::default()
        };
        let menu = menu(&state);
        let time = ui::status::local_time(start);
        assert_eq!(menu.items[0].label, format!("Website — since {time}"));
        assert!(!menu.items[0].enabled);
        assert!(menu.items[1].enabled, "Stop");
        let ItemKind::Submenu(start) = &menu.items[2].kind else {
            panic!("Start is a submenu")
        };
        let recent: Vec<_> = start
            .iter()
            .map(|i| (i.id.clone(), i.label.as_str()))
            .collect();
        let combos = &state.recent.combinations;
        assert_eq!(
            recent,
            [
                (recent_id(&combos[0]), "Acme / Website"),
                (recent_id(&combos[2]), "Docs")
            ],
            "running combination left out"
        );
    }

    #[test]
    fn unreadable_store_disables_stop_and_start() {
        let state = AppState {
            store_error: Some("newer version".into()),
            running: Some(TimeEntry::started(jiff::Timestamp::UNIX_EPOCH)),
            ..AppState::default()
        };
        let menu = menu(&state);
        assert!(!menu.items[1].enabled);
        assert!(!menu.items[2].enabled);
    }

    #[test]
    fn summary_falls_back_to_activity_then_description() {
        let mut entry = TimeEntry::started(jiff::Timestamp::UNIX_EPOCH);
        let mut state = AppState::default();
        let name = |state: &AppState| summary(state).split(" — ").next().unwrap().to_owned();
        state.running = Some(entry.clone());
        assert_eq!(name(&state), "Tracking");
        entry.description = "Fix login".into();
        state.running = Some(entry.clone());
        assert_eq!(name(&state), "Fix login");
        entry.activity = Some("Dev".into());
        state.running = Some(entry);
        assert_eq!(name(&state), "Dev");
    }

    #[test]
    fn item_ids_round_trip() {
        let a = combo(None, "A");
        let menu = menu(&AppState {
            recent: tt_core::worker::Recent {
                combinations: vec![a.clone()],
                ..Default::default()
            },
            ..AppState::default()
        });
        let ids: Vec<_> = menu
            .items
            .iter()
            .flat_map(|i| match &i.kind {
                ItemKind::Submenu(children) => children.clone(),
                _ => vec![i.clone()],
            })
            .filter(|i| i.visible && i.enabled)
            .map(|i| MenuAction::parse(&i.id))
            .collect();
        assert_eq!(
            ids,
            [
                Some(MenuAction::StartRecent(recent_key(&a))),
                Some(MenuAction::StartForm),
                Some(MenuAction::OpenWindow),
                Some(MenuAction::Settings),
                Some(MenuAction::Quit),
            ]
        );
        assert_eq!(MenuAction::parse(STOP), Some(MenuAction::Stop));
        assert_eq!(MenuAction::parse("recent:x"), None);
        assert_eq!(MenuAction::parse(SUMMARY), None);
    }

    #[test]
    fn every_platform_icon_is_embedded_and_decodes() {
        for os in [Os::MacOs, Os::Windows, Os::Linux] {
            let asset = icon(os);
            let rgba = asset.decode().unwrap();
            assert!(rgba.width >= 16 && rgba.width == rgba.height, "{os:?}");
            assert_eq!(asset.template, os == Os::MacOs);
        }
    }

    #[test]
    fn template_icon_is_black_with_alpha() {
        let rgba = icon(Os::MacOs).decode().unwrap();
        let pixels = rgba.pixels.as_chunks::<4>().0;
        assert!(
            pixels
                .iter()
                .all(|&[r, g, b, a]| a == 0 || (r < 16 && g < 16 && b < 16))
        );
        assert!(pixels.iter().any(|p| p[3] > 0), "glyph is empty");
    }

    #[test]
    fn dock_icon_follows_menu_bar_only_and_windows() {
        assert!(!dock_icon_visible(true, false));
        assert!(dock_icon_visible(true, true));
        assert!(dock_icon_visible(false, false));
        assert!(dock_icon_visible(false, true));
    }
}
