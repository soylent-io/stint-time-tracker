//! Domain model, local store, sync engine, provider trait and settings.
//! No UI or platform dependencies.

pub mod breaks;
pub mod catalog;
pub mod clock;
pub mod dirs;
pub mod edit;
pub mod history;
#[cfg(feature = "http")]
pub mod http;
pub mod idle;
pub mod launch;
pub mod local_only;
pub mod model;
pub mod month;
pub mod onboarding;
pub mod os;
pub mod phone_state;
pub mod pomodoro;
pub mod provider;
pub mod registry;
pub mod secrets;
pub mod settings;
pub mod store;
pub mod sync;
#[cfg(any(test, feature = "test-support"))]
pub mod test_env;
#[cfg(any(test, feature = "test-support"))]
pub mod testing;
pub mod timer;
pub mod update;
pub mod worker;

/// A desktop notification's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub body: String,
}
