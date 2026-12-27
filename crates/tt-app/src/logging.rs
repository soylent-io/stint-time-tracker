//! File logging: daily rolling files in `<data_dir>/logs`, at most 7 kept.

use std::io;
use std::path::Path;
use std::sync::Mutex;

use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{Builder, Rotation};
use tracing_subscriber::EnvFilter;
use tt_core::os::Os;

pub const LOG_FILE_PREFIX: &str = "stint";
pub const MAX_LOG_FILES: usize = 7;

/// winit on iOS warns on every event-loop turn, wgpu lists missing GPU features.
const DEFAULT_FILTER: &str = match Os::current() {
    Os::Ios => "info,winit=error,wgpu_core=error",
    Os::Android => "info,wgpu_core=error",
    _ => "info",
};

/// Flush guard of the non-blocking writer; dropped by [`flush`].
static GUARD: Mutex<Option<WorkerGuard>> = Mutex::new(None);

/// Installs the global subscriber. Level comes from `RUST_LOG`, default `info`.
/// Does nothing while a log is open. Call [`flush`] before the process exits.
pub fn init(log_dir: &Path) -> io::Result<()> {
    if GUARD.lock().is_ok_and(|guard| guard.is_some()) {
        return Ok(());
    }
    std::fs::create_dir_all(log_dir)?;
    let appender = Builder::new()
        .rotation(Rotation::DAILY)
        .filename_prefix(LOG_FILE_PREFIX)
        .filename_suffix("log")
        .max_log_files(MAX_LOG_FILES)
        .build(log_dir)
        .map_err(io::Error::other)?;
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_FILTER));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(writer)
        .with_ansi(false)
        .try_init()
        .map_err(io::Error::other)?;
    if let Ok(mut slot) = GUARD.lock() {
        *slot = Some(guard);
    }
    Ok(())
}

/// Writes buffered log lines. Later lines are dropped.
pub fn flush() {
    if let Ok(mut slot) = GUARD.lock() {
        drop(slot.take());
    }
}
