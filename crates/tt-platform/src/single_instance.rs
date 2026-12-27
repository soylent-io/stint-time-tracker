//! One instance per user session, via a local socket (Unix domain socket / Windows named pipe).
//!
//! The first instance listens. A later instance connects, sends `activate` and exits.
//! The socket also accepts `close-window` (used by `cargo xtask footprint`).
//! Each request is answered with `ok`, or `quitting` once the instance is shutting
//! down; a new launch then waits until it can become the first instance itself.
//!
//! iOS and Android run one instance themselves; there only [`InstanceHandle`] exists.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod desktop;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub use desktop::*;

/// Marks the serving instance as quitting (see [`InstanceHandle::release`]).
#[derive(Debug, Clone, Default)]
pub struct InstanceHandle(Arc<AtomicBool>);

impl InstanceHandle {
    /// From now on, requests are answered with `quitting` and not delivered.
    pub fn release(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_released(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}
