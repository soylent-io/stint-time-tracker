//! What Stint keeps on a phone, where the system may end the app at any time.

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::pomodoro::Pomodoro;
use crate::settings::{read_if_present, write_atomic};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PhoneState {
    pub pomodoro: Pomodoro,
    /// The user was asked to allow notifications; Android does not tell.
    pub asked_notifications: bool,
}

impl PhoneState {
    /// Defaults without a file or with an unreadable one.
    pub fn load(file: &Path) -> Self {
        let Some(bytes) = read_if_present(file) else {
            return Self::default();
        };
        serde_json::from_slice(&bytes).unwrap_or_else(|e| {
            tracing::warn!(error = %e, "the phone state is unreadable; starting without");
            Self::default()
        })
    }

    pub fn save(&self, file: &Path) -> io::Result<()> {
        write_atomic(file, &serde_json::to_vec(self)?)
    }
}

#[cfg(test)]
mod tests {
    use jiff::Timestamp;

    use super::*;
    use crate::pomodoro::PomodoroSettings;

    #[test]
    fn round_trips_and_ignores_an_unreadable_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("data").join("phone.json");
        assert_eq!(PhoneState::load(&file), PhoneState::default());
        let mut state = PhoneState {
            asked_notifications: true,
            ..PhoneState::default()
        };
        state
            .pomodoro
            .start(Timestamp::now(), &PomodoroSettings::default());
        state.save(&file).unwrap();
        assert_eq!(PhoneState::load(&file), state);
        std::fs::write(&file, "{\"pomodoro\":7").unwrap();
        assert_eq!(PhoneState::load(&file), PhoneState::default());
    }
}
