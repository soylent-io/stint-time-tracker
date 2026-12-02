//! Input idle time and sleep / screen-lock events.
//!
//! Idle time is read on demand ([`IdleSource::idle_time`]); the app polls it
//! only while an entry runs. Sleep, wake, lock and unlock arrive through a
//! callback ([`watch_session`]). Raw OS values go through pure mappers in the
//! per-platform files, which are unit-tested.

use std::time::Duration;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

/// Sleep, wake, screen lock and unlock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionEvent {
    Sleep,
    Wake,
    Lock,
    Unlock,
}

/// Time since the last keyboard or pointer input.
pub trait IdleSource: Send {
    fn idle_time(&mut self) -> Result<Duration, String>;
    /// Which OS interface this is (Settings, logs).
    fn name(&self) -> &'static str;
}

/// The platform's idle source, or why there is none. `threshold` is the
/// idle threshold; event-based sources (Wayland) need it up front.
pub fn idle_source(threshold: Duration) -> Result<Box<dyn IdleSource>, String> {
    #[cfg(target_os = "macos")]
    {
        let _ = threshold;
        Ok(Box::new(macos::Idle))
    }
    #[cfg(windows)]
    {
        let _ = threshold;
        Ok(Box::new(windows::Idle))
    }
    #[cfg(target_os = "linux")]
    return linux::idle_source(threshold);
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    {
        let _ = threshold;
        Err("not supported on this platform".into())
    }
}

/// Keeps session events coming; dropping it stops them (where possible).
pub struct SessionWatch {
    _inner: Box<dyn std::any::Any>,
}

/// Calls `on_event` for sleep, wake, lock and unlock. macOS: call on the main
/// thread (events arrive on it). Windows: one watcher per process.
pub fn watch_session(
    on_event: impl Fn(SessionEvent) + Send + Sync + 'static,
) -> Result<SessionWatch, String> {
    #[cfg(target_os = "macos")]
    let inner = macos::watch_session(on_event);
    #[cfg(windows)]
    let inner = windows::watch_session(on_event)?;
    #[cfg(target_os = "linux")]
    let inner = linux::watch_session(on_event)?;
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    let inner: Box<dyn std::any::Any> = {
        let _ = on_event;
        return Err("not supported on this platform".into());
    };
    Ok(SessionWatch { _inner: inner })
}
