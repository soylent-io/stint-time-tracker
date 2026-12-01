//! OS integrations behind small, testable interfaces.

pub mod autostart;
pub mod keychain;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod single_instance;
#[cfg(windows)]
pub mod windows;
