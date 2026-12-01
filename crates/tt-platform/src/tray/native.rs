//! macOS and Windows adapter: `tray-icon` with a `muda` menu. Must live on the
//! main thread. Events arrive through the crates' global handlers (no polling).

use std::sync::Arc;

use tray_icon::menu::{self, IsMenuItem, MenuEvent, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

use super::{
    ClickAction, Config, ItemKind, MenuItem, MouseButton, Platform, Tray, TrayEvent, Unavailable,
};

struct NativeTray {
    icon: TrayIcon,
}

pub(super) fn create(
    config: &Config,
    on_event: impl Fn(TrayEvent) + Send + Sync + 'static,
) -> Result<Box<dyn Tray>, Unavailable> {
    let rgba = config.icon.decode().map_err(Unavailable::Failed)?;
    let icon = Icon::from_rgba(rgba.pixels, rgba.width, rgba.height)
        .map_err(|e| Unavailable::Failed(e.to_string()))?;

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
    Ok(Box::new(NativeTray { icon }))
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
