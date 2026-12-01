//! HTTP client: base URL, Bearer token, error mapping to [`ProviderError`]
//! (403 names the refused operation), paging.

use std::time::Duration;

use reqwest::{Method, StatusCode, Url};
use serde::de::DeserializeOwned;
use serde_json::Value;
use tt_core::provider::{ProviderError, Result};

use crate::wire::{ErrorBody, Page};

/// Request timeout; a timeout counts as a network failure.
const TIMEOUT: Duration = Duration::from_secs(30);

/// The API root (`…/api/v1/`) for what the user typed: a scheme is added
/// when missing (`https`), and a pasted `/api/v1` suffix is accepted.
pub fn api_base(server: &str) -> Option<Url> {
    let server = server.trim();
    let (scheme, rest) = server.split_once("://").unwrap_or(("https", server));
    let scheme = scheme.to_ascii_lowercase();
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix("/api/v1").unwrap_or(rest);
    if !matches!(scheme.as_str(), "http" | "https") || rest.is_empty() {
        return None;
    }
    let url = Url::parse(&format!("{scheme}://{rest}/api/v1/")).ok()?;
    url.host_str().is_some_and(|h| !h.is_empty()).then_some(url)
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
    ProviderError::Network(format!("solidtime {what}"))
}

/// A failed request, with solidtime's error key when it sent one.
#[derive(Debug)]
pub struct Failure {
    /// e.g. `time_entry_still_running`.
    pub key: Option<String>,
    pub error: ProviderError,
}

impl From<Failure> for ProviderError {
    fn from(f: Failure) -> Self {
        f.error
    }
}

impl From<ProviderError> for Failure {
    fn from(error: ProviderError) -> Self {
        Self { key: None, error }
    }
}

/// Maps an error response for operation `op` (e.g. "listing time entries").
fn failure(op: &str, status: StatusCode, location: Option<&str>, body: &str) -> Failure {
    let parsed: ErrorBody = serde_json::from_str(body).unwrap_or_default();
    let message = parsed
        .message
        .filter(|m| !m.trim().is_empty())
        .unwrap_or_else(|| status.canonical_reason().unwrap_or("error").to_owned());
    let code = status.as_u16();
    let error = match code {
        401 => ProviderError::Auth("solidtime rejected the API token".into()),
        403 => ProviderError::Rejected {
            status: code,
            message: format!("solidtime does not permit {op} for your role"),
        },
        300..=399 => ProviderError::Rejected {
            status: code,
            message: match location {
                Some(to) => format!("the server redirects to {to}: check the solidtime server URL"),
                None => "unexpected redirect: check the solidtime server URL".into(),
            },
        },
        _ => ProviderError::from_status(code, format!("{op}: {message}")),
    };
    Failure {
        key: parsed.key,
        error,
    }
}

fn parse<T: DeserializeOwned>(status: StatusCode, text: &str) -> Result<T> {
    serde_json::from_str(text).map_err(|e| ProviderError::Service {
        status: status.as_u16(),
        message: format!("unexpected response (is this a solidtime server?): {e}"),
    })
}

pub struct Client {
    http: reqwest::Client,
    /// `None` when the server URL is not usable.
    base: Option<Url>,
    token: String,
}

impl Client {
    pub fn new(server: &str, token: impl Into<String>) -> Self {
        // Process-wide rustls provider (ring); a second install is a no-op error.
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .user_agent(concat!("stint/", env!("CARGO_PKG_VERSION")))
            // A redirect means a wrong URL (e.g. the login page); following it
            // would also turn writes into GETs.
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("HTTP client");
        Self {
            http,
            base: api_base(server),
            token: token.into(),
        }
    }

    /// `path` (relative, e.g. `users/me`) under the API root.
    pub fn url(&self, path: &str, query: &[(&str, &str)]) -> Result<Url> {
        let mut url = self
            .base
            .as_ref()
            .and_then(|b| b.join(path).ok())
            .ok_or_else(|| ProviderError::Auth("the solidtime server URL is not valid".into()))?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        Ok(url)
    }

    /// Sends a request for operation `op`; non-2xx responses are failures.
    pub async fn send(
        &self,
        op: &str,
        method: Method,
        url: Url,
        body: Option<&Value>,
    ) -> std::result::Result<(StatusCode, String), Failure> {
        let mut req = self
            .http
            .request(method, url)
            .bearer_auth(&self.token)
            // Without it Laravel answers auth errors with a login redirect.
            .header(reqwest::header::ACCEPT, "application/json");
        if let Some(b) = body {
            req = req.json(b);
        }
        let resp = req.send().await.map_err(|e| network(&e))?;
        let status = resp.status();
        let location = resp
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let text = resp.text().await.map_err(|e| network(&e))?;
        if status.is_success() {
            Ok((status, text))
        } else {
            Err(failure(op, status, location.as_deref(), &text))
        }
    }

    /// Sends and parses the JSON answer, keeping solidtime's error key.
    pub async fn call<T: DeserializeOwned>(
        &self,
        op: &str,
        method: Method,
        url: Url,
        body: Option<&Value>,
    ) -> std::result::Result<T, Failure> {
        let (status, text) = self.send(op, method, url, body).await?;
        Ok(parse(status, &text)?)
    }

    pub async fn get<T: DeserializeOwned>(&self, op: &str, url: Url) -> Result<T> {
        Ok(self.call(op, Method::GET, url, None).await?)
    }

    /// Every item of a paged collection (`?page=n`).
    pub async fn get_all<T: DeserializeOwned>(
        &self,
        op: &str,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<Vec<T>> {
        let mut items = Vec::new();
        for page in 1.. {
            let n = page.to_string();
            let mut q = query.to_vec();
            q.push(("page", &n));
            let p: Page<T> = self.get(op, self.url(path, &q)?).await?;
            items.extend(p.data);
            if page >= p.meta.last_page {
                break;
            }
        }
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_base_accepts_common_inputs() {
        for (input, want) in [
            (
                "https://app.solidtime.io",
                "https://app.solidtime.io/api/v1/",
            ),
            ("app.solidtime.io/", "https://app.solidtime.io/api/v1/"),
            ("http://localhost:8765", "http://localhost:8765/api/v1/"),
            (" https://t.example/api/v1/ ", "https://t.example/api/v1/"),
            (
                "https://example.com/solidtime",
                "https://example.com/solidtime/api/v1/",
            ),
        ] {
            assert_eq!(api_base(input).unwrap().as_str(), want, "{input}");
        }
        for bad in ["", "ftp://x.example", "https://"] {
            assert!(api_base(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn errors_name_the_operation() {
        let f = failure(
            "listing projects",
            StatusCode::FORBIDDEN,
            None,
            r#"{"message":"This action is unauthorized."}"#,
        );
        assert_eq!(
            f.error,
            ProviderError::Rejected {
                status: 403,
                message: "solidtime does not permit listing projects for your role".into()
            }
        );
        let f = failure(
            "starting a timer",
            StatusCode::BAD_REQUEST,
            None,
            r#"{"error":true,"key":"time_entry_still_running","message":"Time entry is still running"}"#,
        );
        assert_eq!(f.key.as_deref(), Some("time_entry_still_running"));
        assert_eq!(
            f.error.message(),
            "starting a timer: Time entry is still running"
        );
        let f = failure(
            "x",
            StatusCode::UNAUTHORIZED,
            None,
            r#"{"message":"Unauthenticated."}"#,
        );
        assert!(matches!(f.error, ProviderError::Auth(_)));
        let f = failure("x", StatusCode::TOO_MANY_REQUESTS, None, "");
        assert_eq!(f.error.class(), tt_core::provider::ErrorClass::Retryable);
        let f = failure("x", StatusCode::FOUND, None, "");
        assert!(f.error.message().contains("server URL"));
        let f = failure(
            "x",
            StatusCode::MOVED_PERMANENTLY,
            Some("https://t.example/api/v1/users/me"),
            "",
        );
        assert!(f.error.message().contains("redirects to https://t.example"));
    }
}
