//! Notifications: `notify-rust` on macOS and Windows, the freedesktop
//! Notifications service over D-Bus on Linux, the system's service on iOS
//! and Android. A phone also shows them later, while the app does not run.

use std::time::Duration;

#[cfg(target_os = "android")]
#[path = "notify/android.rs"]
mod phone;
#[cfg(target_os = "ios")]
#[path = "notify/ios.rs"]
mod phone;
/// Desktops: nothing to ask, nothing to schedule.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[allow(clippy::unnecessary_wraps)]
mod phone {
    use super::{Later, Permission};

    pub fn schedule(_: &[Later]) -> Result<(), String> {
        Ok(())
    }

    pub fn permission(_asked: bool) -> Result<Permission, String> {
        Ok(Permission::Granted)
    }

    pub fn request() -> Result<(), String> {
        Ok(())
    }
}

/// Whether the user lets the app show notifications. Desktops don't ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    Granted,
    Denied,
    /// The user was not asked yet.
    Unasked,
}

/// A notification to show `after` some time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Later {
    pub after: Duration,
    pub title: String,
    pub body: String,
}

/// Mobile: replaces the notifications still to come with `notices`; without
/// any, those already shown go as well.
pub fn schedule(notices: &[Later]) {
    if let Err(e) = phone::schedule(notices) {
        tracing::warn!(error = %e, "notifications not scheduled");
    }
}

/// The user's choice. `asked`: [`request`] was called before (Android does
/// not tell). May block; not for the UI thread.
pub fn permission(asked: bool) -> Permission {
    phone::permission(asked).unwrap_or_else(|e| {
        tracing::warn!(error = %e, "reading the notification permission failed");
        Permission::Granted
    })
}

/// Asks the user to allow notifications. On iOS it blocks until the answer.
pub fn request() {
    if let Err(e) = phone::request() {
        tracing::warn!(error = %e, "asking for notifications failed");
    }
}

/// macOS: send as this bundle id (avoids notify-rust's `AppleScript` lookup on
/// first use). Elsewhere a no-op.
pub fn set_app_id(bundle_id: &str) {
    #[cfg(target_os = "macos")]
    if let Err(e) = notify_rust::set_application(bundle_id) {
        tracing::debug!(error = %e, "notifications use the default sender");
    }
    #[cfg(not(target_os = "macos"))]
    let _ = bundle_id;
}

/// Shows a notification; failures are logged (no notification service).
pub fn show(app_name: &str, title: &str, body: &str) {
    if let Err(e) = send(app_name, title, body) {
        tracing::warn!(error = %e, "notification not shown");
    }
}

#[cfg(any(target_os = "macos", windows))]
fn send(app_name: &str, title: &str, body: &str) -> Result<(), String> {
    notify_rust::Notification::new()
        .appname(app_name)
        .summary(title)
        .body(body)
        .show()
        .map(drop)
        .map_err(|e| e.to_string())
}

#[cfg(target_os = "linux")]
fn send(app_name: &str, title: &str, body: &str) -> Result<(), String> {
    use std::collections::HashMap;

    let hints: HashMap<&str, zbus::Variant<'_>> = HashMap::new();
    zbus::block_on(async {
        zbus::Connection::session()
            .await?
            .call_method(
                Some("org.freedesktop.Notifications"),
                "/org/freedesktop/Notifications",
                Some("org.freedesktop.Notifications"),
                "Notify",
                &(
                    app_name,
                    0u32,
                    "",
                    title,
                    body,
                    Vec::<&str>::new(),
                    hints,
                    -1i32,
                ),
            )
            .await
    })
    .map(drop)
    .map_err(|e| e.to_string())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn send(_: &str, title: &str, body: &str) -> Result<(), String> {
    phone::show(title, body)
}
