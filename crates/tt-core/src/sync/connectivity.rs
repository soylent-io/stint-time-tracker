//! Connection status of the current account, derived from real provider
//! requests. A network-level failure (no HTTP response) makes the account
//! suspect; a second one, or a failed confirmation check, makes it Offline.
//! Any HTTP response proves the host is reachable. OS network-change hints only
//! trigger checks; they never set the state.

use jiff::{SignedDuration, Timestamp};

use crate::provider::ProviderError;

/// Shown at the top of the main window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Connectivity {
    /// No account is current.
    LocalOnly,
    /// A check the user is waiting for (window opened with stale status, Retry now).
    Checking,
    Online,
    Syncing {
        pending: usize,
    },
    Offline {
        since: Timestamp,
        pending: usize,
    },
    /// The provider's request quota is used up: nothing is sent until `until`.
    Delayed {
        provider: String,
        until: Timestamp,
        pending: usize,
    },
    ProviderError {
        kind: ErrorKind,
        provider: String,
        message: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// Credentials rejected; the account needs attention.
    Auth,
    /// The service answered with a server error.
    Service,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reach {
    Unknown,
    Online,
    /// One network failure; waiting for confirmation.
    Suspect {
        since: Timestamp,
    },
    Offline {
        since: Timestamp,
    },
}

/// What the engine should do after an outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reaction {
    None,
    /// Run a connectivity check to confirm a failure.
    Check,
    /// Back online: wake the queue worker without waiting for backoff.
    Recovered,
}

/// How old `last_ok` may be when a window opens before a check runs.
pub const STALE_AFTER: SignedDuration = SignedDuration::from_secs(60);
/// Check interval while offline.
pub const OFFLINE_CHECK_EVERY: std::time::Duration = std::time::Duration::from_secs(30);

#[derive(Debug, Clone)]
pub struct Tracker {
    reach: Reach,
    last_ok: Option<Timestamp>,
    error: Option<(ErrorKind, String)>,
    /// Rate limited: no requests before this time.
    delayed_until: Option<Timestamp>,
    /// A user-visible check is running.
    checking: bool,
}

impl Default for Tracker {
    fn default() -> Self {
        Self {
            reach: Reach::Unknown,
            last_ok: None,
            error: None,
            delayed_until: None,
            checking: false,
        }
    }
}

impl Tracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records the outcome of any provider request or check (`None` = success).
    pub fn observe(&mut self, error: Option<&ProviderError>, now: Timestamp) -> Reaction {
        match error {
            Some(e) if e.is_network() => match self.reach {
                Reach::Unknown | Reach::Online => {
                    self.reach = Reach::Suspect { since: now };
                    Reaction::Check
                }
                Reach::Suspect { since } => {
                    self.reach = Reach::Offline { since };
                    self.error = None;
                    Reaction::None
                }
                Reach::Offline { .. } => Reaction::None,
            },
            other => {
                // Any response proves the host is reachable.
                self.last_ok = Some(now);
                // A delay lasts until its reset: other answers may come from
                // requests sent before the limit (or from checks).
                if let Some(wait) = other.and_then(ProviderError::rate_limit_wait) {
                    self.delayed_until = Some(now + wait);
                }
                match other {
                    Some(ProviderError::Auth(m)) => self.error = Some((ErrorKind::Auth, m.clone())),
                    Some(ProviderError::Service { message, .. }) => {
                        self.error = Some((ErrorKind::Service, message.clone()));
                    }
                    None | Some(ProviderError::RateLimited { .. }) => self.error = None,
                    Some(_) => {}
                }
                let was_offline = matches!(self.reach, Reach::Offline { .. });
                self.reach = Reach::Online;
                if was_offline {
                    Reaction::Recovered
                } else {
                    Reaction::None
                }
            }
        }
    }

    /// A check the user sees as "Checking…" started. Before the first outcome
    /// the status is "Checking…" too.
    pub fn begin_visible_check(&mut self) {
        self.checking = true;
    }

    /// A check the user would see was not sent.
    pub fn skip_visible_check(&mut self) {
        self.checking = false;
    }

    /// Records a check result.
    pub fn check_done(&mut self, error: Option<&ProviderError>, now: Timestamp) -> Reaction {
        self.checking = false;
        match self.observe(error, now) {
            // A failed check confirms the failure; no further check needed.
            Reaction::Check => {
                self.observe(error, now);
                Reaction::None
            }
            r => r,
        }
    }

    /// The end of a rate limit that is still running at `now`.
    pub fn delayed_until(&self, now: Timestamp) -> Option<Timestamp> {
        self.delayed_until.filter(|until| *until > now)
    }

    pub fn is_offline(&self) -> bool {
        matches!(self.reach, Reach::Offline { .. })
    }

    pub fn is_suspect(&self) -> bool {
        matches!(self.reach, Reach::Suspect { .. })
    }

    pub fn last_ok(&self) -> Option<Timestamp> {
        self.last_ok
    }

    /// A window opened: check when the last success is older than 60 s.
    pub fn is_stale(&self, now: Timestamp) -> bool {
        self.last_ok.is_none_or(|t| now - t > STALE_AFTER)
    }

    /// An error known without a request (stored "needs attention" flag,
    /// credentials that cannot be loaded).
    pub fn set_error(&mut self, kind: ErrorKind, message: String) {
        self.error = Some((kind, message));
    }

    pub fn status(&self, provider: &str, pending: usize, now: Timestamp) -> Connectivity {
        if self.checking || (self.reach == Reach::Unknown && self.error.is_none()) {
            return Connectivity::Checking;
        }
        if let Reach::Offline { since } = self.reach {
            return Connectivity::Offline { since, pending };
        }
        if let Some((kind, message)) = &self.error {
            return Connectivity::ProviderError {
                kind: *kind,
                provider: provider.to_owned(),
                message: message.clone(),
            };
        }
        if let Some(until) = self.delayed_until(now) {
            return Connectivity::Delayed {
                provider: provider.to_owned(),
                until,
                pending,
            };
        }
        if pending > 0 {
            Connectivity::Syncing { pending }
        } else {
            Connectivity::Online
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::at;

    fn net() -> ProviderError {
        ProviderError::Network("timeout".into())
    }

    #[test]
    fn two_network_failures_make_offline() {
        let mut t = Tracker::new();
        t.observe(None, at(10, 0));
        assert_eq!(t.observe(Some(&net()), at(10, 42)), Reaction::Check);
        assert!(!t.is_offline());
        assert_eq!(
            t.status("Jibble", 3, at(12, 0)),
            Connectivity::Syncing { pending: 3 }
        );
        assert_eq!(t.observe(Some(&net()), at(10, 43)), Reaction::None);
        assert_eq!(
            t.status("Jibble", 3, at(12, 0)),
            Connectivity::Offline {
                since: at(10, 42),
                pending: 3
            }
        );
    }

    #[test]
    fn failure_plus_failed_check_makes_offline() {
        let mut t = Tracker::new();
        assert_eq!(t.observe(Some(&net()), at(10, 42)), Reaction::Check);
        assert_eq!(t.check_done(Some(&net()), at(10, 42)), Reaction::None);
        assert!(t.is_offline());
    }

    #[test]
    fn single_transient_failure_stays_online() {
        let mut t = Tracker::new();
        t.observe(None, at(10, 0));
        assert_eq!(t.observe(Some(&net()), at(10, 1)), Reaction::Check);
        assert_eq!(t.check_done(None, at(10, 1)), Reaction::None);
        assert_eq!(t.status("Jibble", 0, at(12, 0)), Connectivity::Online);
    }

    #[test]
    fn first_success_recovers() {
        let mut t = Tracker::new();
        t.observe(Some(&net()), at(10, 0));
        t.observe(Some(&net()), at(10, 0));
        assert_eq!(t.check_done(Some(&net()), at(10, 1)), Reaction::None);
        assert!(t.is_offline());
        assert_eq!(t.check_done(None, at(10, 2)), Reaction::Recovered);
        assert!(!t.is_offline());
    }

    #[test]
    fn http_errors_are_not_offline() {
        let mut t = Tracker::new();
        t.observe(
            Some(&ProviderError::from_status(503, "maintenance")),
            at(10, 0),
        );
        assert_eq!(
            t.status("Jibble", 0, at(12, 0)),
            Connectivity::ProviderError {
                kind: ErrorKind::Service,
                provider: "Jibble".into(),
                message: "maintenance".into()
            }
        );
        t.observe(Some(&ProviderError::from_status(401, "revoked")), at(10, 1));
        assert!(matches!(
            t.status("J", 0, at(12, 0)),
            Connectivity::ProviderError {
                kind: ErrorKind::Auth,
                ..
            }
        ));
        assert!(!t.is_offline());
        // A rejected entry is not an account-level error.
        let mut t = Tracker::new();
        t.observe(Some(&ProviderError::from_status(422, "bad")), at(10, 0));
        assert_eq!(t.status("Jibble", 0, at(12, 0)), Connectivity::Online);
        // An HTTP response while offline recovers.
        t.observe(Some(&net()), at(10, 1));
        t.observe(Some(&net()), at(10, 1));
        assert_eq!(
            t.observe(Some(&ProviderError::from_status(500, "x")), at(10, 2)),
            Reaction::Recovered
        );
    }

    #[test]
    fn rate_limit_delays_until_the_reset() {
        let mut t = Tracker::new();
        t.observe(Some(&ProviderError::from_status(503, "x")), at(10, 0));
        let limited = ProviderError::RateLimited {
            retry_after: Some(SignedDuration::from_mins(5)),
            message: "quota".into(),
        };
        assert_eq!(t.observe(Some(&limited), at(10, 1)), Reaction::None);
        assert_eq!(t.delayed_until(at(10, 2)), Some(at(10, 6)));
        assert_eq!(
            t.status("Toggl", 2, at(10, 2)),
            Connectivity::Delayed {
                provider: "Toggl".into(),
                until: at(10, 6),
                pending: 2
            },
            "replaces the service error"
        );
        assert_eq!(
            t.status("Toggl", 2, at(10, 6)),
            Connectivity::Syncing { pending: 2 }
        );
        assert_eq!(t.delayed_until(at(10, 6)), None);
        // Other outcomes before the reset keep it.
        t.observe(Some(&net()), at(10, 3));
        t.observe(None, at(10, 4));
        t.check_done(None, at(10, 4));
        assert_eq!(t.delayed_until(at(10, 4)), Some(at(10, 6)));
        // Without a reset time: one minute.
        t.observe(Some(&ProviderError::from_status(429, "x")), at(10, 10));
        assert_eq!(t.delayed_until(at(10, 10)), Some(at(10, 11)));
    }

    #[test]
    fn success_clears_errors() {
        let mut t = Tracker::new();
        t.observe(Some(&ProviderError::from_status(500, "x")), at(10, 0));
        t.observe(None, at(10, 1));
        assert_eq!(t.status("Jibble", 0, at(12, 0)), Connectivity::Online);
    }

    #[test]
    fn staleness_and_checking() {
        let mut t = Tracker::new();
        assert!(t.is_stale(at(10, 0)));
        t.observe(None, at(10, 0));
        assert!(!t.is_stale(at(10, 1)));
        assert!(t.is_stale(at(10, 20)));
        t.begin_visible_check();
        assert_eq!(t.status("Jibble", 0, at(12, 0)), Connectivity::Checking);
        t.check_done(None, at(10, 20));
        assert_eq!(t.status("Jibble", 0, at(12, 0)), Connectivity::Online);
    }
}
