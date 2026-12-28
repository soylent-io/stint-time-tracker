//! Start-up on iOS and Android: one window, no desktop integrations.

use std::process::ExitCode;

use tt_core::dirs::AppDirs;

use crate::{logging, run_ui, ui};

/// The iOS entry point: files live in the app's sandbox.
pub fn run() -> ExitCode {
    let Some(dirs) = AppDirs::system() else {
        eprintln!("cannot determine the home directory");
        return ExitCode::FAILURE;
    };
    run_in(&dirs)
}

/// Runs the app on the files in `dirs`. The log stays open afterwards: a
/// relaunched Android activity runs in the same process.
pub fn run_in(dirs: &AppDirs) -> ExitCode {
    if let Err(e) = logging::init(&dirs.log_dir()) {
        eprintln!("file logging disabled: {e}");
    }
    tracing::info!(version = ui::about::VERSION, "starting");
    let phone_state = dirs.phone_state_file();
    run_ui(dirs, None, move |deps| {
        deps.phone_state_file = Some(phone_state.clone());
    })
}
