//! Stint app: startup, lifecycle and UI.

pub mod app;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod desktop;
pub mod logging;
#[cfg(any(target_os = "android", target_os = "ios"))]
mod mobile;
pub mod status;
pub mod theme;
pub mod tray;
pub mod ui;

use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use futures::channel::mpsc::UnboundedReceiver;
use iced::Task;
use tt_core::dirs::{APP_ID, AppDirs};
use tt_core::os::Os;
use tt_core::registry::ProviderRegistry;
use tt_core::secrets::KeyringSecrets;
use tt_core::settings::SettingsStore;
use tt_core::worker::CoreConfig;
use tt_platform::{autostart, keychain};

use crate::app::{App, Deps, Message, Options};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub use desktop::run;
#[cfg(any(target_os = "android", target_os = "ios"))]
pub use mobile::{run, run_in};

/// Runs the UI on the files in `dirs` until the app exits. `os_events` arrive
/// from other threads. `platform` adds the desktop integrations; it is called
/// once the event loop is set up.
fn run_ui(
    dirs: &AppDirs,
    os_events: Option<UnboundedReceiver<Message>>,
    platform: impl Fn(&mut Deps) + 'static,
) -> ExitCode {
    let store = SettingsStore::new(dirs.settings_file());
    let settings = store.load();
    let secrets = match keychain::platform_store() {
        Ok(store) => KeyringSecrets::new(store).with_modifiers(keychain::ITEM_MODIFIERS),
        Err(e) => {
            tracing::warn!(error = %e, "OS credential store unavailable; accounts cannot be added");
            KeyringSecrets::unavailable()
        }
    };
    let core = CoreConfig::new(
        store.clone(),
        Some(dirs.database_file()),
        providers(),
        Arc::new(secrets),
    );
    let os_events = Mutex::new(os_events);

    let result = iced::daemon(
        move || {
            let mut deps = Deps {
                store: store.clone(),
                settings: settings.clone(),
                options: Options {
                    time_format: ui::TimeFormat::system(),
                    ..Options::default()
                },
                instance: None,
                core: core.clone(),
                tray: None,
                os: Os::current(),
                idle_tick_file: None,
                phone_state_file: None,
                session_watch: None,
                updates: None,
            };
            platform(&mut deps);
            let (mut app, effects) = App::boot(deps);
            let events = os_events.lock().ok().and_then(|mut rx| rx.take());
            let task = Task::batch(
                [app.perform(effects)]
                    .into_iter()
                    .chain(events.map(Task::stream)),
            );
            (app, task)
        },
        |app: &mut App, message| {
            let effects = app.update(message);
            app.perform(effects)
        },
        App::view,
    )
    .settings(ui::style::iced_settings())
    .title(App::title)
    .theme(|app: &App, _| app.theme())
    .subscription(App::subscription)
    .run();

    match result {
        Ok(()) => {
            tracing::info!("exiting");
            ExitCode::SUCCESS
        }
        Err(e) => {
            tracing::error!(error = %e, "UI failed");
            eprintln!("UI failed: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Online providers offered for accounts. `JIBBLE_ENV=test` (development)
/// points Jibble at its test environment.
pub fn providers() -> ProviderRegistry {
    let jibble_hosts =
        tt_provider_jibble::Hosts::for_env(&std::env::var("JIBBLE_ENV").unwrap_or_default());
    ProviderRegistry::new()
        .with(tt_provider_jibble::KIND, move |credentials| {
            Arc::new(tt_provider_jibble::Jibble::new(
                jibble_hosts.clone(),
                &credentials,
            ))
        })
        .with(tt_provider_solidtime::KIND, |credentials| {
            Arc::new(tt_provider_solidtime::Solidtime::new(&credentials))
        })
        .with(tt_provider_clockify::KIND, |credentials| {
            Arc::new(tt_provider_clockify::Clockify::new(
                tt_provider_clockify::Hosts::clockify(),
                &credentials,
            ))
        })
        .with(tt_provider_toggl::KIND, |credentials| {
            Arc::new(tt_provider_toggl::Toggl::new(&credentials))
        })
        .with(tt_provider_kimai::KIND, |credentials| {
            Arc::new(tt_provider_kimai::Kimai::new(&credentials))
        })
        .with_check(
            tt_provider_kimai::KIND,
            tt_provider_kimai::provider::credential_warnings,
        )
        .with_check(
            tt_provider_solidtime::KIND,
            tt_provider_solidtime::provider::credential_warnings,
        )
}

/// Makes the OS login item (named by the app id) match the setting. Blocking.
pub(crate) fn reconcile_start_at_login(enabled: bool) -> std::io::Result<autostart::Reconciled> {
    let items = autostart::login_items(APP_ID)?;
    let change = autostart::reconcile(enabled, &*items)?;
    if change != autostart::Reconciled::Unchanged {
        tracing::info!(?change, "login item reconciled with settings");
    }
    Ok(change)
}
