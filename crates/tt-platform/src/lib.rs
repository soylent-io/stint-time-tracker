//! OS integrations behind small, testable interfaces.

#[cfg(target_os = "android")]
pub mod android;
pub mod appearance;
pub mod autostart;
pub mod background;
pub mod clock_format;
pub mod idle;
pub mod keychain;
pub mod links;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod notify;
pub mod single_instance;
pub mod tray;
pub mod update;
#[cfg(windows)]
pub mod windows;
