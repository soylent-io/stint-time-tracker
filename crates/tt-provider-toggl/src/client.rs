//! HTTP client: Basic auth with the API token, the request budget per quota,
//! quota headers, and error mapping to [`ProviderError`].

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use jiff::{SignedDuration, Timestamp};
use reqwest::header::HeaderMap;
use reqwest::{Method, StatusCode, Url};
use serde::de::DeserializeOwned;
use serde_json::Value;
use tt_core::clock::SharedClock;
use tt_core::provider::{ProviderError, Result};

use crate::budget::Budget;
pub use crate::budget::Priority;

/// Toggl Track API v9.
pub const API_BASE: &str = "https://api.track.toggl.com/api/v9/";
/// Request timeout; a timeout counts as a network failure.
const TIMEOUT: Duration = Duration::from_secs(30);
/// Wait after a 429 without `Retry-After` (Toggl: back off for a few minutes).
const RATE_LIMITED_WAIT: SignedDuration = SignedDuration::from_mins(2);
/// A response this recent proves Toggl is reachable without a ping request.
const FRESH: SignedDuration = SignedDuration::from_mins(1);
const QUOTA_REMAINING: &str = "x-toggl-quota-remaining";
const QUOTA_RESETS_IN: &str = "x-toggl-quota-resets-in";

/// Toggl counts requests for user data (`/me…`) and for a workspace
/// separately.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quota {
    User = 0,
    Workspace = 1,
}

impl Quota {
    pub fn of(path: &str) -> Self {
        if path == "me" || path.starts_with("me/") {
            Self::User
        } else {
            Self::Workspace
        }
    }
}

/// No HTTP response: DNS, connect, TLS, timeout.
fn network(e: &reqwest::Error) -> ProviderError {
    let what = if e.is_timeout() {
        "timed out"
    } else if e.is_connect() {
        "could not connect"
    } else {
        "request failed"
    };
    ProviderError::Network(format!("Toggl {what}"))
}

/// Syncing waits `wait` for the quota; changes stay queued (retryable).
pub fn delayed(status: u16, wait: SignedDuration) -> ProviderError {
    let mins = (wait.as_secs().max(1) + 59) / 60;
    ProviderError::Service {
        status,
        message: format!(
            "Syncing delayed: Toggl's hourly API request limit is reached; Stint tries again in about {mins} min"
        ),
    }
}

/// Toggl's error text: a JSON string or plain text, shortened.
fn error_text(status: StatusCode, body: &str) -> String {
    let text = serde_json::from_str::<String>(body)
        .ok()
        .or_else(|| {
            serde_json::from_str::<Value>(body)
                .ok()
                .and_then(|v| v.get("message").and_then(Value::as_str).map(str::to_owned))
        })
        .unwrap_or_else(|| body.to_owned());
    let text = text.trim();
    if text.is_empty() || text.starts_with('<') {
        return status.canonical_reason().unwrap_or("error").to_owned();
    }
    text.chars().take(200).collect()
}

fn header<T: std::str::FromStr>(headers: &HeaderMap, name: &str) -> Option<T> {
    headers.get(name)?.to_str().ok()?.trim().parse().ok()
}

/// Maps an error response for operation `op` (e.g. "listing projects").
fn failure(op: &str, quota: Quota, status: StatusCode, body: &str) -> ProviderError {
    let code = status.as_u16();
    match code {
        // Toggl answers a wrong token with 403; for user data that is the only cause.
        401 | 403 if code == 401 || quota == Quota::User => {
            ProviderError::Auth("Toggl rejected the API token".into())
        }
        403 => ProviderError::Rejected {
            status: code,
            message: format!("Toggl does not permit {op} in this workspace"),
        },
        402 => ProviderError::Rejected {
            status: code,
            message: format!("{op}: needs a paid Toggl plan"),
        },
        _ => ProviderError::from_status(code, format!("{op}: {}", error_text(status, body))),
    }
}

/// A 402 or 429 about request volume, with the wait Toggl asks for.
fn quota_wait(status: StatusCode, headers: &HeaderMap, body: &str) -> Option<SignedDuration> {
    let resets_in = header::<i64>(headers, QUOTA_RESETS_IN).map(SignedDuration::from_secs);
    match status.as_u16() {
        402 => {
            let remaining = header::<u32>(headers, QUOTA_REMAINING);
            let quota = remaining == Some(0)
                || (remaining.is_none() && body.to_ascii_lowercase().contains("quota"));
            quota.then(|| resets_in.unwrap_or(crate::budget::WINDOW))
        }
        429 => Some(
            header::<i64>(headers, reqwest::header::RETRY_AFTER.as_str())
                .map(SignedDuration::from_secs)
                .or(resets_in)
                .unwrap_or(RATE_LIMITED_WAIT),
        ),
        _ => None,
    }
}

fn parse<T: DeserializeOwned>(status: StatusCode, text: &str) -> Result<T> {
    serde_json::from_str(text).map_err(|e| ProviderError::Service {
        status: status.as_u16(),
        message: format!("unexpected response from Toggl: {e}"),
    })
}

/// What one token has spent, shared by every client for it (setup checks
/// and the account's provider draw from the same Toggl quota).
#[derive(Default)]
struct Usage {
    /// Indexed by [`Quota`].
    budgets: [Budget; 2],
    last_success: Option<Timestamp>,
}

/// The [`Usage`] of `token` at `base`, while any client for it lives.
fn usage(base: &Url, token: &str) -> Arc<Mutex<Usage>> {
    static ALL: OnceLock<Mutex<HashMap<String, Weak<Mutex<Usage>>>>> = OnceLock::new();
    let mut all = ALL.get_or_init(Mutex::default).lock().unwrap();
    all.retain(|_, u| u.strong_count() > 0);
    let key = format!("{base} {token}");
    if let Some(u) = all.get(&key).and_then(Weak::upgrade) {
        return u;
    }
    let u = Arc::new(Mutex::default());
    all.insert(key, Arc::downgrade(&u));
    u
}

pub struct Client {
    http: reqwest::Client,
    base: Url,
    token: String,
    clock: SharedClock,
    usage: Arc<Mutex<Usage>>,
}

impl Client {
    pub fn new(base: &str, token: impl Into<String>, clock: SharedClock) -> Self {
        // Process-wide rustls provider (ring); a second install is a no-op error.
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .user_agent(concat!("stint/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("HTTP client");
        let mut base = Url::parse(base).expect("Toggl API base URL");
        if !base.path().ends_with('/') {
            base.set_path(&format!("{}/", base.path()));
        }
        let token = token.into();
        Self {
            http,
            usage: usage(&base, &token),
            base,
            token,
            clock,
        }
    }

    pub fn now(&self) -> Timestamp {
        self.clock.now()
    }

    /// Requests left in `quota`'s budget now.
    pub fn remaining(&self, quota: Quota) -> u32 {
        let now = self.clock.now();
        self.usage.lock().unwrap().budgets[quota as usize].remaining(now)
    }

    /// Whether a request succeeded within the last minute.
    pub fn recently_reached(&self) -> bool {
        let now = self.clock.now();
        self.usage
            .lock()
            .unwrap()
            .last_success
            .is_some_and(|t| now - t < FRESH)
    }

    /// Sends a request for operation `op` to `path` (relative, e.g.
    /// `me/workspaces`) if the budget allows; non-2xx responses are errors.
    pub async fn send(
        &self,
        op: &str,
        priority: Priority,
        method: Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<(StatusCode, String)> {
        let result = self.send_raw(op, priority, method, path, query, body).await;
        // A refused workspace route may be a reset token: then the account
        // needs new credentials, not each entry a manual retry. A check that
        // gets no answer keeps the request queued.
        if let Err(ProviderError::Rejected { status: 403, .. }) = &result
            && Quota::of(path) == Quota::Workspace
        {
            let check = self
                .send_raw(
                    "checking the API token",
                    Priority::Push,
                    Method::GET,
                    "me",
                    &[],
                    None,
                )
                .await;
            if let Err(
                e @ (ProviderError::Auth(_)
                | ProviderError::Network(_)
                | ProviderError::Service { .. }),
            ) = check
            {
                return Err(e);
            }
        }
        result
    }

    async fn send_raw(
        &self,
        op: &str,
        priority: Priority,
        method: Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<(StatusCode, String)> {
        let quota = Quota::of(path);
        let now = self.clock.now();
        self.usage.lock().unwrap().budgets[quota as usize]
            .take(now, priority)
            .map_err(|until| delayed(429, until - now))?;
        let mut url = self
            .base
            .join(path)
            .map_err(|_| ProviderError::Unsupported("invalid Toggl API path"))?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        let mut req = self
            .http
            .request(method, url)
            .basic_auth(&self.token, Some("api_token"));
        if let Some(b) = body {
            req = req.json(b);
        }
        let resp = match req.send().await {
            Ok(resp) => resp,
            Err(e) => {
                // Without a connection Toggl saw nothing (offline checks
                // would otherwise use up the quota); other failures may
                // have reached it.
                if e.is_connect() {
                    self.usage.lock().unwrap().budgets[quota as usize].refund();
                }
                return Err(network(&e));
            }
        };
        let status = resp.status();
        let headers = resp.headers().clone();
        let text = resp.text().await.map_err(|e| network(&e))?;

        let now = self.clock.now();
        let mut usage = self.usage.lock().unwrap();
        if status.is_success() {
            usage.last_success = Some(now);
        }
        let budget = &mut usage.budgets[quota as usize];
        if let (Some(remaining), Some(resets_in)) = (
            header::<u32>(&headers, QUOTA_REMAINING),
            header::<i64>(&headers, QUOTA_RESETS_IN),
        ) {
            budget.observe(now, remaining, SignedDuration::from_secs(resets_in));
        }
        if status.is_success() {
            return Ok((status, text));
        }
        if let Some(wait) = quota_wait(status, &headers, &text) {
            budget.block(now, wait);
            tracing::warn!(
                status = status.as_u16(),
                wait_secs = wait.as_secs(),
                "Toggl request limit reached"
            );
            return Err(delayed(status.as_u16(), wait));
        }
        Err(failure(op, quota, status, &text))
    }

    /// Sends and parses the JSON answer.
    pub async fn call<T: DeserializeOwned>(
        &self,
        op: &str,
        priority: Priority,
        method: Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<T> {
        let (status, text) = self.send(op, priority, method, path, query, body).await?;
        parse(status, &text)
    }

    pub async fn get<T: DeserializeOwned>(
        &self,
        op: &str,
        priority: Priority,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<T> {
        self.call(op, priority, Method::GET, path, query, None)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::HeaderValue;

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.insert(*k, HeaderValue::from_static(v));
        }
        h
    }

    #[test]
    fn me_paths_use_the_user_quota() {
        assert_eq!(Quota::of("me"), Quota::User);
        assert_eq!(Quota::of("me/time_entries/current"), Quota::User);
        assert_eq!(Quota::of("workspaces/1/clients"), Quota::Workspace);
        assert_eq!(Quota::of("metrics"), Quota::Workspace);
    }

    #[test]
    fn quota_402_is_told_apart_from_a_paid_feature() {
        let s = StatusCode::PAYMENT_REQUIRED;
        let quota = headers(&[(QUOTA_REMAINING, "0"), (QUOTA_RESETS_IN, "754")]);
        assert_eq!(
            quota_wait(s, &quota, ""),
            Some(SignedDuration::from_secs(754))
        );
        let feature = headers(&[(QUOTA_REMAINING, "17"), (QUOTA_RESETS_IN, "754")]);
        assert_eq!(quota_wait(s, &feature, "\"Upgrade needed\""), None);
        assert_eq!(
            quota_wait(s, &HeaderMap::new(), "\"You have hit your hourly quota\""),
            Some(crate::budget::WINDOW)
        );
        assert_eq!(quota_wait(s, &HeaderMap::new(), "\"Upgrade needed\""), None);
    }

    #[test]
    fn rate_limit_waits_for_retry_after_or_two_minutes() {
        let s = StatusCode::TOO_MANY_REQUESTS;
        assert_eq!(
            quota_wait(s, &headers(&[("retry-after", "30")]), ""),
            Some(SignedDuration::from_secs(30))
        );
        assert_eq!(
            quota_wait(s, &HeaderMap::new(), ""),
            Some(RATE_LIMITED_WAIT)
        );
        assert_eq!(
            quota_wait(StatusCode::BAD_REQUEST, &HeaderMap::new(), ""),
            None
        );
    }

    #[test]
    fn delayed_is_retryable_and_rounds_up_to_minutes() {
        let e = delayed(402, SignedDuration::from_secs(61));
        assert_eq!(e.class(), tt_core::provider::ErrorClass::Retryable);
        assert!(e.message().starts_with("Syncing delayed"), "{e}");
        assert!(e.message().ends_with("about 2 min"), "{e}");
        assert!(
            delayed(429, SignedDuration::ZERO)
                .message()
                .ends_with("about 1 min")
        );
    }

    #[test]
    fn errors_name_the_operation() {
        let f = |status: u16, quota, body: &str| {
            failure(
                "listing projects",
                quota,
                StatusCode::from_u16(status).unwrap(),
                body,
            )
        };
        assert!(matches!(f(403, Quota::User, ""), ProviderError::Auth(_)));
        assert!(matches!(
            f(401, Quota::Workspace, ""),
            ProviderError::Auth(_)
        ));
        assert_eq!(
            f(403, Quota::Workspace, "").message(),
            "Toggl does not permit listing projects in this workspace"
        );
        assert_eq!(
            f(402, Quota::Workspace, "").message(),
            "listing projects: needs a paid Toggl plan"
        );
        assert_eq!(
            f(400, Quota::Workspace, "\"Invalid project_id\"").message(),
            "listing projects: Invalid project_id"
        );
        assert_eq!(
            f(404, Quota::Workspace, "").message(),
            "listing projects: Not Found"
        );
        assert_eq!(
            f(500, Quota::Workspace, "<html>oops</html>").message(),
            "listing projects: Internal Server Error"
        );
        assert_eq!(
            f(
                409,
                Quota::Workspace,
                r#"{"message":"Time entry already stopped"}"#
            )
            .message(),
            "listing projects: Time entry already stopped"
        );
    }
}
