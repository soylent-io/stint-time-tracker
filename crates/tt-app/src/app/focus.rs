//! macOS: windows opened from the menu bar while another app was in front.

use std::collections::HashMap;

use iced::window;

/// The app (process id) each window was opened from, to go back to it when
/// the window closes: macOS would bring Stint's next window to front instead.
#[derive(Debug, Default)]
pub struct Origins(HashMap<window::Id, i32>);

impl Origins {
    /// `front`: the other app in front; `None` if that is Stint.
    pub fn shown(&mut self, id: window::Id, front: Option<i32>) {
        if let Some(front) = front {
            self.0.insert(id, front);
        }
    }

    /// The user went on in this window, so closing another one stays in Stint.
    pub fn focused(&mut self, id: window::Id) {
        self.0.retain(|window, _| *window == id);
    }

    /// Where to go back to when this window closes.
    pub fn take(&mut self, id: window::Id) -> Option<i32> {
        self.0.remove(&id)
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

/// Brings `app` to front and waits until Stint is no longer active, at most
/// 300 ms.
#[cfg(target_os = "macos")]
pub async fn go_back(app: i32) {
    if !tt_platform::macos::activate_app(app) {
        return;
    }
    for _ in 0..30 {
        if !tt_platform::macos::is_active() {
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
}
