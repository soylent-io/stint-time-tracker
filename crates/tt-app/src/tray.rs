//! Tray / menu bar menu: built from core state, actions parsed back from item ids.

use tt_core::breaks;
use tt_core::model::{BreakType, TimeEntry};
use tt_core::timer::RecentProject;
use tt_core::worker::AppState;
use tt_platform::tray::{MenuItem, TrayMenu, Unavailable};

use crate::ui;

/// What a tray menu item does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Stop,
    /// The recent project with this [`recent_key`].
    StartRecent(u64),
    /// "Start…": the main window with the Start dialog.
    StartForm,
    /// The break type with this [`break_key`].
    TakeBreak(u64),
    EndBreak,
    OpenWindow,
    Settings,
    About,
    Quit,
}

const SUMMARY: &str = "summary";
const STOP: &str = "stop";
const START: &str = "start";
const RECENT: &str = "recent:";
const START_FORM: &str = "start-form";
const BREAK: &str = "break:";
const TAKE_BREAK: &str = "take-break";
const END_BREAK: &str = "end-break";
const OPEN: &str = "open";
const SETTINGS: &str = "settings";
const ABOUT: &str = "about";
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
            ABOUT => Self::About,
            QUIT => Self::Quit,
            END_BREAK => Self::EndBreak,
            _ if id.starts_with(BREAK) => {
                Self::TakeBreak(u64::from_str_radix(id.strip_prefix(BREAK)?, 16).ok()?)
            }
            _ => Self::StartRecent(u64::from_str_radix(id.strip_prefix(RECENT)?, 16).ok()?),
        })
    }
}

/// Identifies a recent project by its names, so a pick from a menu shown
/// before the list changed still starts what it said.
pub fn recent_key(recent: &RecentProject) -> u64 {
    key(recent)
}

/// Identifies a break type by name (see [`recent_key`]).
pub fn break_key(name: &str) -> u64 {
    key(name)
}

fn key(v: &(impl std::hash::Hash + ?Sized)) -> u64 {
    use std::hash::Hasher;
    let mut hasher = std::hash::DefaultHasher::new();
    v.hash(&mut hasher);
    hasher.finish()
}

fn break_id(t: &BreakType) -> String {
    format!("{BREAK}{:016x}", break_key(&t.name))
}

/// "End break" while a break runs (even with breaks off), else "Take a
/// break" (a submenu when there are several types); `None` without break
/// types.
fn break_item(state: &AppState, types: &[BreakType], writable: bool) -> Option<MenuItem> {
    let running = state.running.as_ref();
    if running.is_some_and(TimeEntry::is_break) {
        return Some(MenuItem::action(END_BREAK, "End break", writable));
    }
    if types.is_empty() {
        return None;
    }
    let enabled = writable && running.is_some();
    Some(match types {
        [only] => MenuItem::action(break_id(only), "Take a break", enabled),
        several => MenuItem::submenu(
            TAKE_BREAK,
            "Take a break",
            enabled,
            several
                .iter()
                .map(|t| MenuItem::action(break_id(t), t.to_string(), true))
                .collect(),
        ),
    })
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

pub const NOT_TRACKING: &str = "Not tracking";

/// A break's type name; a work entry's project, else activity, else
/// description; `None` if all empty.
pub fn entry_name(entry: &TimeEntry) -> Option<&str> {
    if entry.is_break() {
        return Some(breaks::name(entry));
    }
    [&entry.project, &entry.activity]
        .into_iter()
        .flatten()
        .chain(Some(&entry.description))
        .map(|s| s.trim())
        .find(|s| !s.is_empty())
}

/// First menu line: the running entry's name and start time, or "Not tracking".
pub fn summary(state: &AppState, time: ui::TimeFormat) -> String {
    let Some(entry) = &state.running else {
        return NOT_TRACKING.to_owned();
    };
    let name = entry_name(entry).unwrap_or("Tracking");
    format!("{name} — since {}", time.clock(entry.start))
}

/// The tray menu: summary, Start…, Start recent ▸, Stop, the break item
/// (with `breaks`), Open window, Settings, About, Quit. Pomodoro and Check for
/// updates stay hidden until their features exist.
pub fn menu(state: &AppState, time: ui::TimeFormat, breaks: &[BreakType]) -> TrayMenu {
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
    let mut items = vec![
        MenuItem::action(SUMMARY, summary(state, time), false),
        MenuItem::action(START_FORM, "Start…", true),
        MenuItem::submenu(START, "Start recent", writable, start_items),
        MenuItem::action(STOP, "Stop", writable && state.running.is_some()),
    ];
    items.extend(break_item(state, breaks, writable));
    items.extend([
        MenuItem::action(POMODORO, "Pomodoro", false).hidden(),
        MenuItem::separator(),
        MenuItem::action(OPEN, "Open window", true),
        MenuItem::action(SETTINGS, "Settings…", true),
        MenuItem::action(ABOUT, "About Stint…", true),
        MenuItem::action(CHECK_UPDATES, "Check for updates…", false).hidden(),
        MenuItem::separator(),
        MenuItem::action(QUIT, "Quit", true),
    ]);
    TrayMenu { items }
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

/// A test break type (also used by the running-entry tests).
#[cfg(test)]
pub(crate) fn break_type(name: &str, minutes: u32) -> BreakType {
    BreakType {
        id: name.to_lowercase(),
        name: name.into(),
        planned_minutes: Some(minutes),
        paid: false,
    }
}

#[cfg(test)]
mod tests {
    use tt_core::model::TimeEntry;
    use tt_platform::tray::ItemKind;

    use super::*;

    const START_INDEX: usize = 2;
    const STOP_INDEX: usize = 3;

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
        let menu = menu(&AppState::default(), ui::TimeFormat::default(), &[]);
        assert_eq!(
            labels(&menu),
            [
                ("Not tracking", false, true),
                ("Start…", true, true),
                ("Start recent", true, true),
                ("Stop", false, true),
                ("Pomodoro", false, false),
                ("Open window", true, true),
                ("Settings…", true, true),
                ("About Stint…", true, true),
                ("Check for updates…", false, false),
                ("Quit", true, true),
            ]
        );
        let ItemKind::Submenu(start) = &menu.items[START_INDEX].kind else {
            panic!("Start recent is a submenu")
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
        let menu = menu(&state, ui::TimeFormat::default(), &[]);
        let time = ui::TimeFormat::default().clock(start);
        assert_eq!(menu.items[0].label, format!("Website — since {time}"));
        assert!(!menu.items[0].enabled);
        assert!(menu.items[STOP_INDEX].enabled, "Stop");
        let ItemKind::Submenu(start) = &menu.items[START_INDEX].kind else {
            panic!("Start recent is a submenu")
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
        let menu = menu(&state, ui::TimeFormat::default(), &[]);
        assert!(!menu.items[STOP_INDEX].enabled);
        assert!(!menu.items[START_INDEX].enabled);
    }

    #[test]
    fn summary_falls_back_to_activity_then_description() {
        let mut entry = TimeEntry::started(jiff::Timestamp::UNIX_EPOCH);
        let mut state = AppState::default();
        let name = |state: &AppState| {
            summary(state, ui::TimeFormat::default())
                .split(" — ")
                .next()
                .unwrap()
                .to_owned()
        };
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
        let menu = menu(
            &AppState {
                recent: tt_core::worker::Recent {
                    combinations: vec![a.clone()],
                    ..Default::default()
                },
                ..AppState::default()
            },
            ui::TimeFormat::default(),
            &[],
        );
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
                Some(MenuAction::StartForm),
                Some(MenuAction::StartRecent(recent_key(&a))),
                Some(MenuAction::OpenWindow),
                Some(MenuAction::Settings),
                Some(MenuAction::About),
                Some(MenuAction::Quit),
            ]
        );
        assert_eq!(MenuAction::parse(STOP), Some(MenuAction::Stop));
        assert_eq!(MenuAction::parse("recent:x"), None);
        assert_eq!(MenuAction::parse(SUMMARY), None);
    }

    #[test]
    fn break_item_follows_stop_by_types_and_state() {
        let time = ui::TimeFormat::default();
        let mut state = AppState::default();
        // No break types: no item.
        assert_eq!(labels(&menu(&state, time, &[]))[3].0, "Stop");
        assert_eq!(labels(&menu(&state, time, &[]))[4].0, "Pomodoro");
        // One type: an action, disabled while nothing runs.
        let lunch = break_type("Lunch", 30);
        let one = menu(&state, time, std::slice::from_ref(&lunch));
        assert_eq!(labels(&one)[4], ("Take a break", false, true));
        state.running = Some(TimeEntry::started(jiff::Timestamp::UNIX_EPOCH));
        let one = menu(&state, time, std::slice::from_ref(&lunch));
        assert_eq!(labels(&one)[4], ("Take a break", true, true));
        assert_eq!(
            MenuAction::parse(&one.items[4].id),
            Some(MenuAction::TakeBreak(break_key("Lunch")))
        );
        // Two types: a submenu with names and planned durations.
        let two = menu(
            &state,
            time,
            &[lunch.clone(), break_type("Coffee break", 15)],
        );
        let ItemKind::Submenu(children) = &two.items[4].kind else {
            panic!("a submenu of break types")
        };
        let names: Vec<_> = children.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(names, ["Lunch — 30 min", "Coffee break — 15 min"]);
        assert_eq!(
            MenuAction::parse(&children[1].id),
            Some(MenuAction::TakeBreak(break_key("Coffee break")))
        );
        // On break: "End break" and the summary names the break.
        state.running = Some(tt_core::breaks::entry(
            "Lunch",
            jiff::Timestamp::UNIX_EPOCH,
            jiff::Timestamp::UNIX_EPOCH,
        ));
        let on_break = menu(&state, time, &[lunch]);
        assert_eq!(labels(&on_break)[4], ("End break", true, true));
        // Breaks off (no types) while a break runs: still "End break".
        assert_eq!(labels(&menu(&state, time, &[]))[4].0, "End break");
        assert_eq!(MenuAction::parse(END_BREAK), Some(MenuAction::EndBreak));
        assert!(on_break.items[0].label.starts_with("Lunch — since"));
    }

    #[test]
    fn dock_icon_follows_menu_bar_only_and_windows() {
        assert!(!dock_icon_visible(true, false));
        assert!(dock_icon_visible(true, true));
        assert!(dock_icon_visible(false, false));
        assert!(dock_icon_visible(false, true));
    }
}
