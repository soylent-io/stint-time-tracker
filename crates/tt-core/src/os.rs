//! Operating system family.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    MacOs,
    Windows,
    Linux,
    Ios,
    Android,
}

impl Os {
    /// What texts call the machine the app runs on.
    pub const fn this_device(self) -> &'static str {
        if self.is_mobile() {
            "this device"
        } else {
            "this computer"
        }
    }

    /// The OS this binary was built for.
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::MacOs
        } else if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "ios") {
            Self::Ios
        } else if cfg!(target_os = "android") {
            Self::Android
        } else {
            Self::Linux
        }
    }

    /// A phone or tablet: one window, no tray, no login items.
    pub const fn is_mobile(self) -> bool {
        matches!(self, Self::Ios | Self::Android)
    }
}
