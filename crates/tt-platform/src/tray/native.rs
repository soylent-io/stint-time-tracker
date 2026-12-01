//! macOS and Windows adapter: `tray-icon` with a `muda` menu. Must live on the
//! main thread. Events arrive through the crates' global handlers (no polling).

use std::sync::Arc;

use tray_icon::menu::{self, IsMenuItem, MenuEvent, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

use super::icons::Asset;
use super::{
    ClickAction, Config, ItemKind, MenuItem, MouseButton, Platform, Status, StatusChange, Tray,
    TrayEvent, Unavailable,
};

struct NativeTray {
    icon: TrayIcon,
    status: Option<Status>,
}

fn native_icon(asset: &Asset) -> Result<Icon, String> {
    let rgba = asset.decode()?;
    Icon::from_rgba(rgba.pixels, rgba.width, rgba.height).map_err(|e| e.to_string())
}

pub(super) fn create(
    config: &Config,
    on_event: impl Fn(TrayEvent) + Send + Sync + 'static,
) -> Result<Box<dyn Tray>, Unavailable> {
    let icon = native_icon(&config.icon).map_err(Unavailable::Failed)?;

    let on_event = Arc::new(on_event);
    let on_menu = on_event.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        on_menu(TrayEvent::Menu(event.id().0.clone()));
    })));
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::Click {
            button,
            button_state: tray_icon::MouseButtonState::Up,
            ..
        } = event
        {
            let button = match button {
                tray_icon::MouseButton::Left => MouseButton::Primary,
                tray_icon::MouseButton::Right => MouseButton::Secondary,
                tray_icon::MouseButton::Middle => MouseButton::Middle,
            };
            if super::click_action(Platform::CURRENT, button) == ClickAction::OpenWindow {
                on_event(TrayEvent::Activate);
            }
        }
    }));

    let builder = TrayIconBuilder::new();
    #[cfg(target_os = "macos")]
    let builder = if config.icon.template {
        builder.with_icon_templated(icon)
    } else {
        builder.with_icon(icon)
    };
    #[cfg(windows)]
    let builder = builder.with_icon(icon);
    let icon = builder
        .with_tooltip(&config.tooltip)
        .with_menu_on_left_click(
            super::click_action(Platform::CURRENT, MouseButton::Primary) == ClickAction::OpenMenu,
        )
        .build()
        .map_err(|e| Unavailable::Failed(e.to_string()))?;
    #[cfg(target_os = "macos")]
    macos::use_monospaced_digits(&icon);
    Ok(Box::new(NativeTray { icon, status: None }))
}

impl Tray for NativeTray {
    fn set_menu(&mut self, model: &super::TrayMenu) {
        let menu = menu::Menu::new();
        for item in model.items.iter().filter_map(build) {
            if let Err(e) = menu.append(item.as_ref()) {
                tracing::warn!(error = %e, "adding tray menu item failed");
            }
        }
        self.icon.set_menu(Some(Box::new(menu)));
    }

    fn set_status(&mut self, status: &Status) {
        let change = StatusChange::between(self.status.as_ref(), status);
        if let Some(asset) = change.icon {
            match native_icon(&asset) {
                #[cfg(target_os = "macos")]
                Ok(icon) => {
                    let result = if asset.template {
                        self.icon.set_icon_templated(Some(icon))
                    } else {
                        self.icon.set_icon(Some(icon))
                    };
                    if let Err(e) = result {
                        tracing::warn!(error = %e, "setting tray icon failed");
                    }
                }
                #[cfg(windows)]
                Ok(icon) => {
                    if let Err(e) = self.icon.set_icon(Some(icon)) {
                        tracing::warn!(error = %e, "setting tray icon failed");
                    }
                }
                Err(e) => tracing::warn!(error = %e, "tray icon unreadable"),
            }
        }
        // Windows has no title; tray-icon ignores it there.
        if let Some(title) = change.title {
            self.icon.set_title(title);
        }
        if let Some(tooltip) = change.tooltip
            && let Err(e) = self.icon.set_tooltip(Some(tooltip))
        {
            tracing::warn!(error = %e, "setting tray tooltip failed");
        }
        self.status = Some(status.clone());
    }

    fn shows_title(&self) -> bool {
        Platform::CURRENT == Platform::MacOs
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use objc2_06::MainThreadMarker;
    use objc2_app_kit_03::{NSFont, NSFontWeightRegular};

    /// Fixed-width digits, so the ticking title keeps its width.
    pub(super) fn use_monospaced_digits(icon: &tray_icon::TrayIcon) {
        let (Some(mtm), Some(item)) = (MainThreadMarker::new(), icon.ns_status_item()) else {
            return;
        };
        let Some(button) = item.button(mtm) else {
            return;
        };
        // SAFETY: documented AppKit calls on the main thread.
        #[allow(unsafe_code)]
        unsafe {
            let size = NSFont::menuBarFontOfSize(0.0).pointSize();
            let font = NSFont::monospacedDigitSystemFontOfSize_weight(size, NSFontWeightRegular);
            button.setFont(Some(&font));
        }
    }
}

/// muda has no hidden items: invisible ones are left out.
fn build(item: &MenuItem) -> Option<Box<dyn IsMenuItem>> {
    if !item.visible {
        return None;
    }
    Some(match &item.kind {
        ItemKind::Separator => Box::new(PredefinedMenuItem::separator()),
        ItemKind::Action => Box::new(menu::MenuItem::with_id(
            item.id.as_str(),
            escape(&item.label),
            item.enabled,
            None,
        )),
        ItemKind::Submenu(children) => {
            let submenu = Submenu::with_id(item.id.as_str(), escape(&item.label), item.enabled);
            for child in children.iter().filter_map(build) {
                if let Err(e) = submenu.append(child.as_ref()) {
                    tracing::warn!(error = %e, "adding tray submenu item failed");
                }
            }
            Box::new(submenu)
        }
    })
}

/// muda reads `&` as an access-key marker; `&&` shows one `&`.
fn escape(label: &str) -> String {
    label.replace('&', "&&")
}

#[cfg(test)]
mod tests {
    #[test]
    fn ampersands_are_escaped() {
        assert_eq!(super::escape("R&D && QA"), "R&&D &&&& QA");
    }
}
