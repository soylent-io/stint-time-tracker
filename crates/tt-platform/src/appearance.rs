//! Whether the OS asks apps for a dark appearance.

/// `true` when apps should be dark; `false` also when the OS states no
/// preference. Blocking (D-Bus on Linux): call off the UI thread.
pub fn prefers_dark() -> Result<bool, String> {
    imp::prefers_dark()
}

#[cfg(target_os = "macos")]
mod imp {
    #![allow(unsafe_code)]

    use objc2_foundation::{NSString, NSUserDefaults};

    // Fallible on the other platforms.
    #[allow(clippy::unnecessary_wraps)]
    pub fn prefers_dark() -> Result<bool, String> {
        // SAFETY: plain getters with valid arguments; `NSUserDefaults` is thread-safe.
        let style = unsafe {
            NSUserDefaults::standardUserDefaults()
                .stringForKey(&NSString::from_str("AppleInterfaceStyle"))
        };
        // Absent when light.
        Ok(style.is_some_and(|s| s.to_string() == "Dark"))
    }
}

#[cfg(windows)]
mod imp {
    const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

    pub fn prefers_dark() -> Result<bool, String> {
        windows_registry::CURRENT_USER
            .open(PERSONALIZE)
            .and_then(|key| key.get_u32("AppsUseLightTheme"))
            .map(|light| light == 0)
            .map_err(|e| e.to_string())
    }
}

#[cfg(target_os = "linux")]
mod imp {
    /// Asks the XDG desktop portal.
    pub fn prefers_dark() -> Result<bool, String> {
        zbus::block_on(async {
            zbus::Connection::session()
                .await?
                .call_method(
                    Some("org.freedesktop.portal.Desktop"),
                    "/org/freedesktop/portal/desktop",
                    Some("org.freedesktop.portal.Settings"),
                    "ReadOne",
                    &("org.freedesktop.appearance", "color-scheme"),
                )
                .await
        })
        .and_then(|reply| is_dark(&reply))
        .map_err(|e| e.to_string())
    }

    /// A `color-scheme` reply: 1 is dark, 2 light, 0 no preference.
    pub(super) fn is_dark(reply: &zbus::Message) -> zbus::Result<bool> {
        let scheme: zbus::OwnedVariant = reply.body().deserialize()?;
        Ok(u32::try_from(scheme)? == 1)
    }
}

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
mod imp {
    pub fn prefers_dark() -> Result<bool, String> {
        Err("not supported on this platform".into())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn system_answers() {
        // Runs the OS query; the answer depends on the machine.
        let _ = super::prefers_dark();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn portal_color_schemes() {
        let dark = |scheme: zbus::Variant<'_>| {
            let reply = zbus::Message::method_call("/p", "M")
                .build(&(scheme,))
                .unwrap();
            super::imp::is_dark(&reply).ok()
        };
        assert_eq!(dark(1u32.into()), Some(true));
        assert_eq!(dark(2u32.into()), Some(false));
        assert_eq!(dark(0u32.into()), Some(false));
        assert_eq!(dark("dark".into()), None);
    }
}
