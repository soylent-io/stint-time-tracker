//! solidtime provider for Stint: personal access token, one organization,
//! catalog, and time entries as solidtime timers. API notes: `API_NOTES.md`.

pub mod client;
pub mod provider;
pub mod wire;

pub use provider::{DISPLAY_NAME, KIND, Solidtime};
