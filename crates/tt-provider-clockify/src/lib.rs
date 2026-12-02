//! Clockify provider for Stint: API key, one workspace, catalog, and time
//! entries as Clockify timers. API notes: `API_NOTES.md`.

pub mod client;
pub mod hosts;
pub mod provider;
pub mod wire;

pub use hosts::Hosts;
pub use provider::{Clockify, DISPLAY_NAME, KIND};
