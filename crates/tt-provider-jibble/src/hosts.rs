//! Jibble API hosts per environment (`JIBBLE_ENV`: `prod`, the default, or
//! `test` for Jibble's test environment).

/// Base URLs of the Jibble services.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hosts {
    /// Token endpoint.
    pub identity: String,
    /// Organizations, people, clients, projects, activities.
    pub workspace: String,
    /// Punches, hour entries, latest punch.
    pub tracking: String,
    /// Pay periods and timesheets.
    pub attendance: String,
}

impl Hosts {
    /// Hosts for an environment name; unknown names mean production.
    pub fn for_env(env: &str) -> Self {
        let env = if env.trim().eq_ignore_ascii_case("test") {
            "test"
        } else {
            "prod"
        };
        Self {
            identity: format!("https://identity.{env}.jibble.io"),
            workspace: format!("https://workspace.{env}.jibble.io/v1"),
            tracking: format!("https://time-tracking.{env}.jibble.io/v1"),
            attendance: format!("https://time-attendance.{env}.jibble.io/v1"),
        }
    }

    /// All services at one base URL (wiremock tests).
    pub fn local(base: &str) -> Self {
        Self {
            identity: base.to_owned(),
            workspace: format!("{base}/v1"),
            tracking: format!("{base}/v1"),
            attendance: format!("{base}/v1"),
        }
    }

    pub fn token_url(&self) -> String {
        format!("{}/connect/token", self.identity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_selects_hosts() {
        assert_eq!(
            Hosts::for_env("test").tracking,
            "https://time-tracking.test.jibble.io/v1"
        );
        assert_eq!(
            Hosts::for_env("TEST ").identity,
            "https://identity.test.jibble.io"
        );
        assert_eq!(Hosts::for_env("prod"), Hosts::for_env("prod"));
        assert_eq!(Hosts::for_env(""), Hosts::for_env("prod"));
        assert_eq!(
            Hosts::for_env("prod").token_url(),
            "https://identity.prod.jibble.io/connect/token"
        );
    }
}
