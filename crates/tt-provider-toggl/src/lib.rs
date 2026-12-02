//! Toggl provider for Stint (Toggl 2.0 API): API key, one workspace, catalog, time
//! entries, and a request budget for Toggl's hourly API quota. API notes:
//! `API_NOTES.md`.

mod budget;
pub mod client;
pub mod provider;
mod wire;

pub use provider::{DISPLAY_NAME, KIND, Toggl};
