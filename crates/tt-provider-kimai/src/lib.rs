//! Kimai provider for Stint: server URL and API token, catalog, and time
//! entries as Kimai timesheets in the user's Kimai time zone. API notes:
//! `API_NOTES.md`.

pub mod client;
pub mod provider;
mod time;
mod wire;

pub use provider::{DISPLAY_NAME, KIND, Kimai};
