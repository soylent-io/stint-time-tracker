//! Tray / menu bar icon: a platform-neutral menu model and one adapter per OS
//! (`tray-icon` + `muda` on macOS and Windows, `ksni` on Linux).
//!
//! The app builds a [`TrayMenu`] from its state and hands it to a [`Tray`];
//! menu picks and icon clicks come back as [`TrayEvent`]s through a callback.

pub mod icons;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(any(target_os = "macos", windows))]
mod native;

/// One menu entry. `id` is what [`TrayEvent::Menu`] reports when it is picked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
    pub id: String,
    pub label: String,
    pub enabled: bool,
    pub visible: bool,
    pub kind: ItemKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemKind {
    Action,
    Submenu(Vec<MenuItem>),
    Separator,
}

impl MenuItem {
    pub fn action(id: impl Into<String>, label: impl Into<String>, enabled: bool) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            enabled,
            visible: true,
            kind: ItemKind::Action,
        }
    }

    pub fn submenu(
        id: impl Into<String>,
        label: impl Into<String>,
        enabled: bool,
        items: Vec<MenuItem>,
    ) -> Self {
        Self {
            kind: ItemKind::Submenu(items),
            ..Self::action(id, label, enabled)
        }
    }

    pub fn separator() -> Self {
        Self {
            kind: ItemKind::Separator,
            ..Self::action("", "", false)
        }
    }

    #[must_use]
    pub fn hidden(self) -> Self {
        Self {
            visible: false,
            ..self
        }
    }
}

/// The whole tray menu, top to bottom.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrayMenu {
    pub items: Vec<MenuItem>,
}

/// User input on the tray, delivered to the callback given to [`create`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayEvent {
    /// A menu item with this id was picked.
    Menu(String),
    /// The icon was clicked where that opens the main window (see [`click_action`]).
    Activate,
}

/// What the icon shows: image, text next to it (macOS title, Linux label)
/// and tooltip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub icon: icons::Asset,
    /// `None` = icon only.
    pub title: Option<String>,
    pub tooltip: String,
}

/// The parts of a [`Status`] that differ from the previous one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatusChange {
    pub icon: Option<icons::Asset>,
    pub title: Option<Option<String>>,
    pub tooltip: Option<String>,
}

impl StatusChange {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn between(previous: Option<&Status>, next: &Status) -> Self {
        Self {
            icon: previous
                .is_none_or(|p| p.icon != next.icon)
                .then_some(next.icon),
            title: previous
                .is_none_or(|p| p.title != next.title)
                .then(|| next.title.clone()),
            tooltip: previous
                .is_none_or(|p| p.tooltip != next.tooltip)
                .then(|| next.tooltip.clone()),
        }
    }
}

/// A live tray icon. Dropping it removes the icon.
pub trait Tray {
    /// Replaces the menu. Callers skip identical menus.
    fn set_menu(&mut self, menu: &TrayMenu);
    /// Applies what changed since the last status (see [`StatusChange::between`]).
    fn set_status(&mut self, change: &StatusChange);
    /// The title is visible next to the icon (macOS; Linux hosts with labels).
    fn shows_title(&self) -> bool;
}

/// A [`Tray`] that records the menus and status changes it is given (tests).
#[derive(Debug, Clone, Default)]
pub struct Recorder {
    pub menus: std::sync::Arc<std::sync::Mutex<Vec<TrayMenu>>>,
    pub changes: std::sync::Arc<std::sync::Mutex<Vec<StatusChange>>>,
    pub shows_title: bool,
}

impl Tray for Recorder {
    fn set_menu(&mut self, menu: &TrayMenu) {
        self.menus.lock().unwrap().push(menu.clone());
    }

    fn set_status(&mut self, change: &StatusChange) {
        self.changes.lock().unwrap().push(change.clone());
    }

    fn shows_title(&self) -> bool {
        self.shows_title
    }
}

/// Why no tray icon could be shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unavailable {
    /// Linux: no `StatusNotifierItem` host (e.g. GNOME without the `AppIndicator` extension).
    NoHost(String),
    /// Creating the icon failed.
    Failed(String),
}

impl std::fmt::Display for Unavailable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoHost(reason) => write!(f, "no tray host: {reason}"),
            Self::Failed(reason) => write!(f, "tray icon failed: {reason}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    MacOs,
    Windows,
    Linux,
}

impl Platform {
    #[cfg(target_os = "macos")]
    pub const CURRENT: Self = Self::MacOs;
    #[cfg(windows)]
    pub const CURRENT: Self = Self::Windows;
    #[cfg(not(any(target_os = "macos", windows)))]
    pub const CURRENT: Self = Self::Linux;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Primary,
    Secondary,
    Middle,
}

/// What a click on the icon does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickAction {
    /// The OS opens the menu; the app does nothing.
    OpenMenu,
    OpenWindow,
    Ignore,
}

/// macOS: any click opens the menu. Windows and Linux: primary click opens the
/// window, secondary click the menu.
pub fn click_action(platform: Platform, button: MouseButton) -> ClickAction {
    match (platform, button) {
        (Platform::MacOs, _) | (_, MouseButton::Secondary) => ClickAction::OpenMenu,
        (_, MouseButton::Primary) => ClickAction::OpenWindow,
        (_, MouseButton::Middle) => ClickAction::Ignore,
    }
}

/// What the tray shows before any menu or status is set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Linux `StatusNotifierItem` id (e.g. the app's short name).
    pub id: String,
    pub tooltip: String,
    pub icon: icons::Asset,
}

/// Shows the tray icon with an empty menu. Call on the main thread after the
/// event loop started (macOS needs a running `NSApplication`).
///
/// One tray per process: on macOS and Windows the adapter takes over the
/// process-wide `muda` menu and `tray-icon` event handlers.
pub fn create(
    config: &Config,
    on_event: impl Fn(TrayEvent) + Send + Sync + 'static,
) -> Result<Box<dyn Tray>, Unavailable> {
    #[cfg(any(target_os = "macos", windows))]
    return native::create(config, on_event);
    #[cfg(target_os = "linux")]
    return linux::create(config, on_event);
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    {
        let _ = (config, on_event);
        Err(Unavailable::Failed("unsupported platform".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_routing_per_platform() {
        use ClickAction::{Ignore, OpenMenu, OpenWindow};
        use MouseButton::{Middle, Primary, Secondary};
        use Platform::{Linux, MacOs, Windows};
        let table = [
            (MacOs, Primary, OpenMenu),
            (MacOs, Secondary, OpenMenu),
            (MacOs, Middle, OpenMenu),
            (Windows, Primary, OpenWindow),
            (Windows, Secondary, OpenMenu),
            (Windows, Middle, Ignore),
            (Linux, Primary, OpenWindow),
            (Linux, Secondary, OpenMenu),
            (Linux, Middle, Ignore),
        ];
        for (platform, button, expected) in table {
            assert_eq!(
                click_action(platform, button),
                expected,
                "{platform:?} {button:?}"
            );
        }
    }

    fn status(png: &'static [u8], title: Option<&str>, tooltip: &str) -> Status {
        Status {
            icon: icons::Asset {
                png,
                template: false,
            },
            title: title.map(Into::into),
            tooltip: tooltip.into(),
        }
    }

    #[test]
    fn status_change_names_only_what_differs() {
        let a = status(b"a", Some("00:00:01"), "Website — 00:00");
        let all = StatusChange::between(None, &a);
        assert_eq!(all.icon, Some(a.icon));
        assert_eq!(all.title, Some(Some("00:00:01".into())));
        assert_eq!(all.tooltip, Some("Website — 00:00".into()));

        assert_eq!(StatusChange::between(Some(&a), &a), StatusChange::default());
        let tick = status(b"a", Some("00:00:02"), "Website — 00:00");
        assert_eq!(
            StatusChange::between(Some(&a), &tick),
            StatusChange {
                title: Some(Some("00:00:02".into())),
                ..StatusChange::default()
            }
        );
        let stopped = status(b"b", None, "Not tracking");
        let change = StatusChange::between(Some(&tick), &stopped);
        assert_eq!(change.icon, Some(stopped.icon));
        assert_eq!(change.title, Some(None));
        assert_eq!(change.tooltip, Some("Not tracking".into()));
    }

    #[test]
    fn hidden_items_keep_their_place() {
        let item = MenuItem::action("x", "X", true).hidden();
        assert!(!item.visible);
        assert_eq!(item.id, "x");
        assert_eq!(MenuItem::separator().kind, ItemKind::Separator);
    }
}
