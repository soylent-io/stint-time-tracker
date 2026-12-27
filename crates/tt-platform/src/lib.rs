//! OS integrations behind small, testable interfaces.

pub mod appearance;
pub mod autostart;
pub mod clock_format;
pub mod idle;
pub mod keychain;
pub mod links;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod notify;
#[cfg_attr(
    any(target_os = "android", target_os = "ios"),
    path = "single_instance_mobile.rs"
)]
pub mod single_instance;
pub mod tray;
#[cfg(windows)]
pub mod windows;
