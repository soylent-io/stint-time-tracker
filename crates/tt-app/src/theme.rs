//! Light/dark theme from the OS setting.

use iced::Theme;
use tt_core::settings::ThemePreference;

/// The window theme for the setting and the detected OS theme. `None` lets
/// iced follow the system theme until detection has run.
pub fn resolve(preference: ThemePreference, os: Option<Theme>) -> Option<Theme> {
    match preference {
        ThemePreference::System => os,
        ThemePreference::Light => Some(Theme::Light),
        ThemePreference::Dark => Some(Theme::Dark),
    }
}

fn theme_for(dark: bool) -> Theme {
    if dark { Theme::Dark } else { Theme::Light }
}

/// The theme for a phone's mode; light when it states none.
pub fn from_mode(mode: iced::theme::Mode) -> Theme {
    theme_for(mode == iced::theme::Mode::Dark)
}

/// Reads the OS appearance. Blocking (D-Bus on Linux): call off the UI thread.
pub fn detect() -> Theme {
    tt_platform::appearance::prefers_dark().map_or_else(
        |e| {
            tracing::debug!(error = %e, "OS theme detection failed");
            Theme::Light
        },
        theme_for,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_and_os_mode_resolve_to_theme() {
        use ThemePreference::{Dark, Light, System};
        for (preference, os_dark, expected) in [
            (System, false, Theme::Light),
            (System, true, Theme::Dark),
            (Light, true, Theme::Light),
            (Light, false, Theme::Light),
            (Dark, false, Theme::Dark),
            (Dark, true, Theme::Dark),
        ] {
            assert_eq!(
                resolve(preference, Some(theme_for(os_dark))),
                Some(expected),
                "{preference} with a dark OS: {os_dark}"
            );
        }
        assert_eq!(resolve(System, None), None);
        assert_eq!(resolve(Dark, None), Some(Theme::Dark));
    }
}
