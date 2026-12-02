//! Jibble provider for Stint: OAuth client credentials, catalog, and time as
//! clock-in/out punches or hour entries. API notes: `API_NOTES.md`.

pub mod breaks;
pub mod client;
pub mod duration;
pub mod hosts;
pub mod odata;
pub mod provider;
pub mod timeline;
pub mod wire;

pub use hosts::Hosts;
pub use provider::{DISPLAY_NAME, Jibble, KIND};
