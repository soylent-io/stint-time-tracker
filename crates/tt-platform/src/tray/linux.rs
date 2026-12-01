//! Linux adapter: a `StatusNotifierItem` via `ksni` on its own D-Bus thread. No GTK.

use std::sync::Arc;

use ksni::blocking::{Handle, TrayMethods};

use super::{Config, ItemKind, MenuItem, Tray, TrayEvent, TrayMenu, Unavailable};

type OnEvent = Arc<dyn Fn(TrayEvent) + Send + Sync>;

/// State the ksni thread reads when the host asks for properties.
struct Sni {
    id: String,
    tooltip: String,
    icon: Vec<ksni::Icon>,
    menu: TrayMenu,
    on_event: OnEvent,
}

impl ksni::Tray for Sni {
    fn id(&self) -> String {
        self.id.clone()
    }

    fn title(&self) -> String {
        self.tooltip.clone()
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
}

impl Tray for LinuxTray {
    fn set_menu(&mut self, menu: &TrayMenu) {
        let menu = menu.clone();
        if self.handle.update(move |sni| sni.menu = menu).is_none() {
            tracing::warn!("tray service stopped; menu not updated");
        }
    }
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
    let rgba = config.icon.decode().map_err(Unavailable::Failed)?;
    let sni = Sni {
        id: config.id.clone(),
        tooltip: config.tooltip.clone(),
        icon: vec![ksni::Icon {
            width: i32::try_from(rgba.width).unwrap_or(0),
            height: i32::try_from(rgba.height).unwrap_or(0),
            data: rgba_to_argb(&rgba.pixels),
        }],
        menu: TrayMenu::default(),
        on_event: Arc::new(on_event),
    };
    let handle = sni.spawn().map_err(|e| map_error(&e))?;
    Ok(Box::new(LinuxTray { handle }))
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
            tooltip: "t".into(),
            icon: vec![],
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
    fn pixels_become_argb() {
        assert_eq!(
            rgba_to_argb(&[1, 2, 3, 4, 5, 6, 7, 8]),
            [4, 1, 2, 3, 8, 5, 6, 7]
        );
    }
}
