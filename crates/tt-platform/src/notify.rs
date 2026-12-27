//! Desktop notifications: `notify-rust` on macOS and Windows, the
//! freedesktop Notifications service over D-Bus on Linux.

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

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
fn send(_: &str, _: &str, _: &str) -> Result<(), String> {
    Err("not supported on this platform".into())
}
