//! OS integrations behind small, testable interfaces.

pub mod autostart;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod single_instance;
#[cfg(windows)]
pub mod windows;
