//! Start-up on macOS, Windows and Linux: one instance, tray, login item, idle
//! detection.

use std::process::ExitCode;
use std::sync::Arc;

use futures::channel::mpsc::{UnboundedSender, unbounded};
use tt_core::dirs::{APP_ID, AppDirs};
use tt_core::launch::LaunchOptions;
use tt_core::os::Os;
use tt_platform::single_instance::{self, Instance, InstanceKey, Request};

use crate::app::{self, Message};
use crate::{logging, run_ui, status, ui};

mod updates;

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
    tt_platform::notify::set_app_id(APP_ID);

    // OS events (second launch, macOS Dock/Quit) arrive on other threads.
    let (tx, rx) = unbounded();
    let is_primary = primary.is_some();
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
    {
        tt_platform::macos::set_process_name(ui::MENU_NAME);
        if launch.background {
            tt_platform::macos::remember_frontmost_app();
        }
    }

    let idle_tick_file = dirs.data_dir.join("idle-tick");
    let updates = Arc::new(updates::Desktop::new(&dirs, launch.update_url.clone()));
    // Another instance may still be installing an update; one with its own
    // profile is primary next to it.
    if is_primary && launch.profile_dir.is_none() {
        let cleaner = updates.clone();
        std::thread::spawn(move || cleaner.clean());
    }
    let status = run_ui(&dirs, Some(rx), move |deps| {
        #[cfg(target_os = "macos")]
        install_macos_hooks(tx.clone());
        deps.options.manage_login_items = launch.profile_dir.is_none();
        deps.options.background = launch.background;
        deps.instance.clone_from(&instance);
        deps.tray = Some(tray_factory(tx.clone()));
        deps.idle_tick_file = Some(idle_tick_file.clone());
        deps.session_watch = watch_session(tx.clone());
        deps.updates = Some(updates.clone());
    });
    logging::flush();
    status
}

/// Sleep, wake, lock and unlock, sent into the OS event channel.
fn watch_session(tx: UnboundedSender<Message>) -> Option<tt_platform::idle::SessionWatch> {
    tt_platform::idle::watch_session(move |event| {
        let _ = tx.unbounded_send(Message::Session(event, jiff::Timestamp::now()));
    })
    .inspect_err(|e| tracing::warn!(error = %e, "sleep and lock events unavailable"))
    .ok()
}

/// The platform tray, with its events sent into the OS event channel.
fn tray_factory(tx: UnboundedSender<Message>) -> app::TrayFactory {
    Box::new(move || {
        // The first call in the running event loop.
        #[cfg(target_os = "macos")]
        tt_platform::macos::extend_app_menu();
        let config = tt_platform::tray::Config {
            id: ui::SHORT_NAME.to_owned(),
            tooltip: ui::APP_NAME.to_owned(),
            icon: status::icon(Os::current(), status::TrackState::NotTracking, false),
        };
        tt_platform::tray::create(&config, move |event| {
            let _ = tx.unbounded_send(Message::Tray(event));
        })
    })
}

#[cfg(target_os = "macos")]
fn install_macos_hooks(tx: UnboundedSender<Message>) {
    use tt_platform::macos::{AppEvent, install_app_hooks};
    install_app_hooks(move |event| {
        let message = match event {
            AppEvent::Reopen => Message::Reopen,
            AppEvent::TerminateRequested => Message::TerminateRequested,
            AppEvent::About => Message::OpenAbout,
            AppEvent::CheckForUpdates => Message::CheckForUpdates,
            AppEvent::Settings => Message::OpenSettings,
        };
        let _ = tx.unbounded_send(message);
    });
}
