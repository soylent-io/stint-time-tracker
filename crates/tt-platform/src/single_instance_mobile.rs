//! Mobile systems run one instance themselves: the desktop interface, never
//! acquired.

use std::io;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    Activate,
    CloseWindow,
}

#[derive(Debug, Clone, Default)]
pub struct InstanceHandle;

impl InstanceHandle {
    pub fn release(&self) {}
}

#[derive(Debug, Clone)]
pub struct InstanceKey;

impl InstanceKey {
    pub fn for_app(_: &str, _: &Path) -> Self {
        Self
    }

    pub fn in_profile(_: &str, _: &Path) -> Self {
        Self
    }
}

#[derive(Debug)]
pub enum Instance {
    Primary(PrimaryInstance),
    Secondary,
}

/// Never exists.
#[derive(Debug)]
pub enum PrimaryInstance {}

impl PrimaryInstance {
    pub fn serve(self, _: impl Fn(Request) + Send + Sync + 'static) -> io::Result<InstanceHandle> {
        match self {}
    }
}

/// Always `Unsupported`.
pub fn acquire(_: &InstanceKey) -> io::Result<Instance> {
    Err(io::ErrorKind::Unsupported.into())
}
