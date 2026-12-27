//! Stint desktop app: startup, lifecycle and UI.

pub mod app;
pub mod logging;
pub mod status;
pub mod theme;
pub mod tray;
pub mod ui;

use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use iced::Task;
use tt_core::dirs::{APP_ID, AppDirs};
use tt_core::launch::LaunchOptions;
use tt_core::registry::ProviderRegistry;
use tt_core::secrets::KeyringSecrets;
use tt_core::settings::SettingsStore;
use tt_core::worker::CoreConfig;
use tt_platform::autostart::{self, AutoLaunchItems};
use tt_platform::single_instance::{self, Instance, InstanceKey, Request};

use crate::app::{App, Deps, Message, Options};

#[allow(clippy::too_many_lines)] // linear startup sequence
pub fn run() -> ExitCode {
    let launch = LaunchOptions::from_env();
    let (dirs, key) = if let Some(profile) = &launch.profile_dir {
        if let Err(e) = std::fs::create_dir_all(profile) {
            eprintln!("cannot create profile dir {}: {e}", profile.display());
            return ExitCode::FAILURE;
        }
        (
            AppDirs::in_profile(profile),
            InstanceKey::in_profile(APP_ID, profile),
        )
    } else {
        let Some(dirs) = AppDirs::system() else {
            eprintln!("cannot determine the home directory");
            return ExitCode::FAILURE;
        };
        // Socket fallback location on Linux without `XDG_RUNTIME_DIR`.
        let _ = std::fs::create_dir_all(&dirs.data_dir);
        let key = InstanceKey::for_app(APP_ID, &dirs.data_dir);
        (dirs, key)
    };

    let (primary, instance_error) = match single_instance::acquire(&key) {
        Ok(Instance::Secondary) => return ExitCode::SUCCESS,
        Ok(Instance::Primary(primary)) => (Some(primary), None),
        Err(e) => (None, Some(e)),
    };

    if let Err(e) = logging::init(&dirs.log_dir()) {
        eprintln!("file logging disabled: {e}");
    }
    tracing::info!(version = ui::about::VERSION, ?launch, "starting");
    // Logged only now: there is no console on Windows.
    if let Some(e) = instance_error {
        eprintln!("single-instance check failed, continuing: {e}");
        tracing::warn!(error = %e, "single-instance check failed, continuing");
    }

    let store = SettingsStore::new(dirs.settings_file());
    let idle_tick_file = dirs.data_dir.join("idle-tick");
    tt_platform::notify::set_app_id(APP_ID);
    let settings = store.load();
    let secrets = match tt_platform::keychain::platform_store() {
        Ok(store) => KeyringSecrets::new(store),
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

    // OS events (second launch, macOS Dock/Quit) arrive on other threads.
    let (tx, rx) = futures::channel::mpsc::unbounded();
    let instance = primary.and_then(|primary| {
        let tx = tx.clone();
        primary
            .serve(move |request| {
                let message = match request {
                    Request::Activate => Message::Activate,
                    Request::CloseWindow => Message::CloseKind(app::WindowKind::Main),
                };
                let _ = tx.unbounded_send(message);
            })
            .inspect_err(|e| tracing::warn!(error = %e, "single-instance listener failed"))
            .ok()
    });
    #[cfg(target_os = "macos")]
    if launch.background {
        tt_platform::macos::remember_frontmost_app();
    }
    let os_events = Arc::new(Mutex::new(Some(rx)));

    let result = iced::daemon(
        move || {
            #[cfg(target_os = "macos")]
            install_macos_hooks(tx.clone());
            let (mut app, effects) = App::boot(Deps {
                store: store.clone(),
                settings: settings.clone(),
                options: Options {
                    manage_login_items: launch.profile_dir.is_none(),
                    background: launch.background,
                    time_format: ui::TimeFormat::system(),
                },
                instance: instance.clone(),
                core: core.clone(),
                tray: tray_factory(tx.clone()),
                os: tt_core::os::Os::current(),
                idle_tick_file: Some(idle_tick_file.clone()),
                session_watch: watch_session(tx.clone()),
            });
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

    let status = match result {
        Ok(()) => {
            tracing::info!("exiting");
            ExitCode::SUCCESS
        }
        Err(e) => {
            tracing::error!(error = %e, "UI failed");
            eprintln!("UI failed: {e}");
            ExitCode::FAILURE
        }
    };
    logging::flush();
    status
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
    let items = AutoLaunchItems::for_current_exe(APP_ID)?;
    let change = autostart::reconcile(enabled, &items)?;
    if change != autostart::Reconciled::Unchanged {
        tracing::info!(?change, "login item reconciled with settings");
    }
    Ok(change)
}

/// Sleep, wake, lock and unlock, sent into the OS event channel.
fn watch_session(
    tx: futures::channel::mpsc::UnboundedSender<Message>,
) -> Option<tt_platform::idle::SessionWatch> {
    tt_platform::idle::watch_session(move |event| {
        let _ = tx.unbounded_send(Message::Session(event, jiff::Timestamp::now()));
    })
    .inspect_err(|e| tracing::warn!(error = %e, "sleep and lock events unavailable"))
    .ok()
}

/// The platform tray, with its events sent into the OS event channel.
fn tray_factory(tx: futures::channel::mpsc::UnboundedSender<Message>) -> app::TrayFactory {
    Box::new(move || {
        let config = tt_platform::tray::Config {
            id: ui::SHORT_NAME.to_owned(),
            tooltip: ui::APP_NAME.to_owned(),
            icon: status::icon(
                tt_core::os::Os::current(),
                status::TrackState::NotTracking,
                false,
            ),
        };
        tt_platform::tray::create(&config, move |event| {
            let _ = tx.unbounded_send(Message::Tray(event));
        })
    })
}

#[cfg(target_os = "macos")]
fn install_macos_hooks(tx: futures::channel::mpsc::UnboundedSender<Message>) {
    use tt_platform::macos::{AppEvent, install_app_hooks};
    install_app_hooks(move |event| {
        let message = match event {
            AppEvent::Reopen => Message::Reopen,
            AppEvent::TerminateRequested => Message::TerminateRequested,
        };
        let _ = tx.unbounded_send(message);
    });
}
