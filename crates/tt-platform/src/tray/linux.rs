//! Linux adapter: a `StatusNotifierItem` via `ksni` on its own D-Bus thread. No GTK.

use std::sync::Arc;

use ksni::blocking::{Handle, TrayMethods};

use super::icons::Asset;
use super::{
    Config, ItemKind, MenuItem, Status, StatusChange, Tray, TrayEvent, TrayMenu, Unavailable,
};

type OnEvent = Arc<dyn Fn(TrayEvent) + Send + Sync>;

/// State the ksni thread reads when the host asks for properties.
struct Sni {
    id: String,
    /// App name (`Title`); constant.
    name: String,
    tooltip: String,
    icon: Vec<ksni::Icon>,
    /// `XAyatanaLabel`; empty = none.
    label: String,
    menu: TrayMenu,
    on_event: OnEvent,
}

impl ksni::Tray for Sni {
    fn id(&self) -> String {
        self.id.clone()
    }

    fn title(&self) -> String {
        self.name.clone()
    }

    fn x_ayatana_label(&self) -> String {
        self.label.clone()
    }

    /// The widest text the label can take, so the panel does not jiggle.
    fn x_ayatana_label_guide(&self) -> String {
        label_guide(&self.label)
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.icon.clone()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: self.tooltip.clone(),
            ..ksni::ToolTip::default()
        }
    }

    /// Primary click opens the window (see [`super::click_action`]).
    fn activate(&mut self, _x: i32, _y: i32) {
        (self.on_event)(TrayEvent::Activate);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        to_ksni(&self.menu.items)
    }
}

struct LinuxTray {
    handle: Handle<Sni>,
    status: Option<Status>,
    shows_label: bool,
}

impl LinuxTray {
    fn update(&self, f: impl FnOnce(&mut Sni) + Send) {
        if self.handle.update(f).is_none() {
            tracing::warn!("tray service stopped; not updated");
        }
    }
}

impl Tray for LinuxTray {
    fn set_menu(&mut self, menu: &TrayMenu) {
        let menu = menu.clone();
        self.update(move |sni| sni.menu = menu);
    }

    /// One D-Bus update with only the changed properties.
    fn set_status(&mut self, status: &Status) {
        let change = StatusChange::between(self.status.as_ref(), status);
        let icon = match change.icon.as_ref().map(pixmap).transpose() {
            Ok(icon) => icon,
            Err(e) => {
                tracing::warn!(error = %e, "tray icon unreadable");
                None
            }
        };
        let label = change
            .title
            .filter(|_| self.shows_label)
            .map(Option::unwrap_or_default);
        let tooltip = change.tooltip;
        if icon.is_some() || label.is_some() || tooltip.is_some() {
            self.update(move |sni| {
                if let Some(icon) = icon {
                    sni.icon = icon;
                }
                if let Some(label) = label {
                    sni.label = label;
                }
                if let Some(tooltip) = tooltip {
                    sni.tooltip = tooltip;
                }
            });
        }
        self.status = Some(status.clone());
    }

    fn shows_title(&self) -> bool {
        self.shows_label
    }
}

fn pixmap(asset: &Asset) -> Result<Vec<ksni::Icon>, String> {
    let rgba = asset.decode()?;
    Ok(vec![ksni::Icon {
        width: i32::try_from(rgba.width).unwrap_or(0),
        height: i32::try_from(rgba.height).unwrap_or(0),
        data: rgba_to_argb(&rgba.pixels),
    }])
}

/// Hosts known to draw `XAyatanaLabel` next to the icon, from
/// `XDG_CURRENT_DESKTOP` (colon-separated): KDE Plasma and GNOME/Unity with
/// the `AppIndicator` extension.
fn shows_labels(current_desktop: &str) -> bool {
    current_desktop.split(':').any(|d| {
        ["kde", "gnome", "unity", "ubuntu"]
            .iter()
            .any(|known| d.eq_ignore_ascii_case(known))
    })
}

/// Digits become `0`: the guide is as wide as any time with the same layout.
fn label_guide(label: &str) -> String {
    label
        .chars()
        .map(|c| if c.is_ascii_digit() { '0' } else { c })
        .collect()
}

/// Not waited for: a stuck bus must not delay quitting, and the item goes
/// away with the D-Bus connection anyway.
impl Drop for LinuxTray {
    fn drop(&mut self) {
        drop(self.handle.shutdown());
    }
}

pub(super) fn create(
    config: &Config,
    on_event: impl Fn(TrayEvent) + Send + Sync + 'static,
) -> Result<Box<dyn Tray>, Unavailable> {
    let sni = Sni {
        id: config.id.clone(),
        name: config.tooltip.clone(),
        tooltip: config.tooltip.clone(),
        icon: pixmap(&config.icon).map_err(Unavailable::Failed)?,
        label: String::new(),
        menu: TrayMenu::default(),
        on_event: Arc::new(on_event),
    };
    let handle = sni.spawn().map_err(|e| map_error(&e))?;
    Ok(Box::new(LinuxTray {
        handle,
        status: None,
        shows_label: shows_labels(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()),
    }))
}

/// No watcher on the bus or no host showing items means "no tray host";
/// anything else is a failure.
fn map_error(e: &ksni::Error) -> Unavailable {
    match e {
        ksni::Error::Watcher(_) | ksni::Error::WontShow => Unavailable::NoHost(e.to_string()),
        _ => Unavailable::Failed(e.to_string()),
    }
}

/// RGBA rows → ARGB32 in network byte order, as `StatusNotifierItem` expects.
fn rgba_to_argb(rgba: &[u8]) -> Vec<u8> {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[r, g, b, a]| [a, r, g, b])
        .collect()
}

fn to_ksni(items: &[MenuItem]) -> Vec<ksni::MenuItem<Sni>> {
    items
        .iter()
        .map(|item| match &item.kind {
            ItemKind::Separator => ksni::MenuItem::Separator,
            ItemKind::Action => {
                let id = item.id.clone();
                ksni::menu::StandardItem {
                    label: escape(&item.label),
                    enabled: item.enabled,
                    visible: item.visible,
                    activate: Box::new(move |sni: &mut Sni| {
                        (sni.on_event)(TrayEvent::Menu(id.clone()));
                    }),
                    ..ksni::menu::StandardItem::default()
                }
                .into()
            }
            ItemKind::Submenu(children) => ksni::menu::SubMenu {
                label: escape(&item.label),
                enabled: item.enabled,
                visible: item.visible,
                submenu: to_ksni(children),
                ..ksni::menu::SubMenu::default()
            }
            .into(),
        })
        .collect()
}

/// Underscores mark access keys in SNI labels; `__` shows one underscore.
fn escape(label: &str) -> String {
    label.replace('_', "__")
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    fn sni(events: Arc<Mutex<Vec<TrayEvent>>>, menu: TrayMenu) -> Sni {
        Sni {
            id: "app".into(),
            name: "App".into(),
            tooltip: "t".into(),
            icon: vec![],
            label: String::new(),
            menu,
            on_event: Arc::new(move |e| events.lock().unwrap().push(e)),
        }
    }

    #[test]
    fn menu_converts_in_order_with_flags_submenus_and_ids() {
        let events = Arc::new(Mutex::new(Vec::new()));
        let menu = TrayMenu {
            items: vec![
                MenuItem::action("summary", "Not_tracking", false),
                MenuItem::action("stop", "Stop", true),
                MenuItem::submenu(
                    "start",
                    "Start",
                    true,
                    vec![MenuItem::action("recent:0", "Acme / Web", true)],
                ),
                MenuItem::separator(),
                MenuItem::action("pomodoro", "Pomodoro", true).hidden(),
            ],
        };
        let mut tray = sni(events.clone(), menu);
        let items = ksni::Tray::menu(&tray);
        assert_eq!(items.len(), 5);
        let ksni::MenuItem::Standard(summary) = &items[0] else {
            panic!("summary")
        };
        assert_eq!(summary.label, "Not__tracking");
        assert!(!summary.enabled);
        let ksni::MenuItem::Standard(stop) = &items[1] else {
            panic!("stop")
        };
        assert!(stop.enabled && stop.visible);
        let ksni::MenuItem::SubMenu(start) = &items[2] else {
            panic!("start")
        };
        assert_eq!(start.label, "Start");
        assert!(matches!(items[3], ksni::MenuItem::Separator));
        let ksni::MenuItem::Standard(pomodoro) = &items[4] else {
            panic!("pomodoro")
        };
        assert!(!pomodoro.visible);

        let ksni::MenuItem::Standard(recent) = &start.submenu[0] else {
            panic!("recent")
        };
        (recent.activate)(&mut tray);
        (stop.activate)(&mut tray);
        assert_eq!(
            *events.lock().unwrap(),
            [
                TrayEvent::Menu("recent:0".into()),
                TrayEvent::Menu("stop".into())
            ]
        );
    }

    #[test]
    fn primary_click_activates() {
        let events = Arc::new(Mutex::new(Vec::new()));
        let mut tray = sni(events.clone(), TrayMenu::default());
        ksni::Tray::activate(&mut tray, 0, 0);
        assert_eq!(*events.lock().unwrap(), [TrayEvent::Activate]);
    }

    #[test]
    fn missing_host_means_no_host() {
        assert!(matches!(
            map_error(&ksni::Error::WontShow),
            Unavailable::NoHost(_)
        ));
    }

    #[test]
    fn label_hosts_from_current_desktop() {
        for (desktop, labels) in [
            ("KDE", true),
            ("ubuntu:GNOME", true),
            ("GNOME", true),
            ("Unity", true),
            ("XFCE", false),
            ("X-Cinnamon", false),
            ("", false),
        ] {
            assert_eq!(shows_labels(desktop), labels, "{desktop}");
        }
    }

    #[test]
    fn label_guide_keeps_layout_with_widest_digits() {
        assert_eq!(label_guide("Docs · 12:34:56"), "Docs · 00:00:00");
        assert_eq!(label_guide(""), "");
    }

    #[test]
    fn pixels_become_argb() {
        assert_eq!(
            rgba_to_argb(&[1, 2, 3, 4, 5, 6, 7, 8]),
            [4, 1, 2, 3, 8, 5, 6, 7]
        );
    }
}
