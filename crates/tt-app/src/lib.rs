//! Stint desktop app: startup, lifecycle and UI.

pub mod app;
pub mod logging;
pub mod theme;
pub mod ui;

use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use iced::Task;
use tt_core::dirs::{APP_ID, AppDirs};
use tt_core::launch::LaunchOptions;
use tt_core::settings::SettingsStore;
use tt_platform::autostart::{self, AutoLaunchItems};
use tt_platform::single_instance::{self, Instance, InstanceKey, Request};

use crate::app::{App, Deps, Message, Options};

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
    let settings = store.load();

    // OS events (second launch, macOS Dock/Quit) arrive on other threads.
    let (tx, rx) = futures::channel::mpsc::unbounded();
    let instance = primary.and_then(|primary| {
        let tx = tx.clone();
        primary
            .serve(move |request| {
                let message = match request {
                    Request::Activate => Message::Activate,
                    Request::CloseWindow => Message::CloseMainWindow,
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
            let (app, effects) = App::boot(Deps {
                store: store.clone(),
                settings: settings.clone(),
                options: Options {
                    manage_login_items: launch.profile_dir.is_none(),
                    background: launch.background,
                },
                instance: instance.clone(),
            });
            let events = os_events.lock().ok().and_then(|mut rx| rx.take());
            let task = Task::batch(
                [App::perform(effects)]
                    .into_iter()
                    .chain(events.map(Task::stream)),
            );
            (app, task)
        },
        |app: &mut App, message| App::perform(app.update(message)),
        App::view,
    )
    .title(|_: &App, _| ui::APP_NAME.to_owned())
    .theme(|app: &App, _| app.theme())
    .subscription(App::subscription)
    .run();

    let code = match result {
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
    code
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
