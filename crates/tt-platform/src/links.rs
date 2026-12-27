//! Opening links in the user's browser.

use std::io;

/// Opens `url` in the default browser without waiting for it.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn open(url: &str) -> io::Result<()> {
    open::that_detached(url)
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn open(_: &str) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}
