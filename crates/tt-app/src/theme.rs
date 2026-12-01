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

/// Theme for an OS appearance reported by `dark-light`; light when unspecified.
pub fn theme_for(mode: dark_light::Mode) -> Theme {
    match mode {
        dark_light::Mode::Dark => Theme::Dark,
        dark_light::Mode::Light | dark_light::Mode::Unspecified => Theme::Light,
    }
}

/// Reads the OS appearance. Blocking (D-Bus on Linux): call off the UI thread.
pub fn detect() -> Theme {
    dark_light::detect().map_or_else(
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
    fn maps_os_mode_to_theme() {
        assert_eq!(theme_for(dark_light::Mode::Dark), Theme::Dark);
        assert_eq!(theme_for(dark_light::Mode::Light), Theme::Light);
        assert_eq!(theme_for(dark_light::Mode::Unspecified), Theme::Light);
    }

    #[test]
    fn setting_and_os_mode_resolve_to_theme() {
        use ThemePreference::{Dark, Light, System};
        use dark_light::Mode;
        for (preference, os, expected) in [
            (System, Mode::Light, Theme::Light),
            (System, Mode::Dark, Theme::Dark),
            (System, Mode::Unspecified, Theme::Light),
            (Light, Mode::Dark, Theme::Light),
            (Light, Mode::Light, Theme::Light),
            (Dark, Mode::Light, Theme::Dark),
            (Dark, Mode::Dark, Theme::Dark),
        ] {
            assert_eq!(
                resolve(preference, Some(theme_for(os))),
                Some(expected),
                "{preference} with OS {os:?}"
            );
        }
        assert_eq!(resolve(System, None), None);
        assert_eq!(resolve(Dark, None), Some(Theme::Dark));
    }
}
