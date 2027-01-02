//! macOS: windows opened from the menu bar while another app was in front.

use std::collections::HashMap;

use iced::window;

/// The app (process id) each window was opened from, to go back to it when
/// the window closes: macOS would bring Stint's next window to front instead.
#[derive(Debug, Default)]
pub struct Origins(HashMap<window::Id, Origin>);

#[derive(Debug)]
struct Origin {
    app: i32,
    /// The window has had the focus.
    focused: bool,
}

impl Origins {
    /// `front`: the other app in front; `None` if that is Stint.
    pub fn shown(&mut self, id: window::Id, front: Option<i32>) {
        if let Some(app) = front {
            let focused = false;
            self.0.insert(id, Origin { app, focused });
        }
    }

    /// The user went on in this window, so closing another one stays in Stint.
    pub fn focused(&mut self, id: window::Id) {
        self.0.retain(|window, _| *window == id);
        if let Some(origin) = self.0.get_mut(&id) {
            origin.focused = true;
        }
    }

    /// The user left this window, so the app in front before it is another one
    /// next time. winit also reports this for a new window, before its focus.
    pub fn unfocused(&mut self, id: window::Id) {
        if self.0.get(&id).is_some_and(|origin| origin.focused) {
            self.0.remove(&id);
        }
    }

    /// Where to go back to when this window closes.
    pub fn take(&mut self, id: window::Id) -> Option<i32> {
        self.0.remove(&id).map(|origin| origin.app)
    }
}

#[cfg(target_os = "macos")]
pub fn front_app() -> Option<i32> {
    tt_platform::macos::other_app_in_front()
}

#[cfg(not(target_os = "macos"))]
pub fn front_app() -> Option<i32> {
    None
}

/// Brings `app` to front if Stint is active, and waits until it no longer is,
/// at most 300 ms.
#[cfg(target_os = "macos")]
pub async fn go_back(app: i32) {
    use tt_platform::macos::{activate_app, is_active};
    if !is_active() || !activate_app(app) {
        return;
    }
    for _ in 0..30 {
        if !is_active() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    tracing::debug!(app, "still active");
}

#[cfg(not(target_os = "macos"))]
pub fn go_back(_: i32) -> std::future::Ready<()> {
    std::future::ready(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_goes_back_unless_another_window_was_used() {
        let (about, main) = (window::Id::unique(), window::Id::unique());
        let mut origins = Origins::default();
        origins.shown(about, Some(7));
        origins.focused(about);
        assert_eq!(origins.take(about), Some(7));
        assert_eq!(origins.take(about), None, "once");

        origins.shown(about, Some(7));
        origins.focused(main);
        assert_eq!(origins.take(about), None);

        // Opened from Stint itself.
        origins.shown(about, None);
        assert_eq!(origins.take(about), None);
    }

    #[test]
    fn leaving_a_window_forgets_its_origin() {
        let about = window::Id::unique();
        let mut origins = Origins::default();
        origins.shown(about, Some(7));
        origins.unfocused(about);
        origins.focused(about);
        assert_eq!(origins.take(about), Some(7), "new, not left");

        origins.shown(about, Some(7));
        origins.focused(about);
        origins.unfocused(about);
        origins.focused(about);
        assert_eq!(origins.take(about), None);
    }
}
