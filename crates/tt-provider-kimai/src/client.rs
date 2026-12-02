//! HTTP client: server URL, Bearer token, error mapping to [`ProviderError`],
//! paging.

use std::time::Duration;

use reqwest::{Method, StatusCode, Url};
use serde::de::DeserializeOwned;
use serde_json::Value;
use tt_core::provider::{ProviderError, Result};

/// Request timeout; a timeout counts as a network failure.
const TIMEOUT: Duration = Duration::from_secs(30);
/// Items per page (Kimai's maximum).
pub const PAGE: usize = 500;
/// In a 404 message: the URL, not the record, is wrong.
pub const CHECK_URL: &str = "check the Kimai server URL";

/// The API root (`…/api/`) for what the user typed: `https://` is added when
/// the scheme is missing, a pasted `/api` suffix is accepted, sub-paths stay.
pub fn api_base(server: &str) -> Option<Url> {
    let server = server.trim();
    let (scheme, rest) = server.split_once("://").unwrap_or(("https", server));
    let scheme = scheme.to_ascii_lowercase();
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix("/api").unwrap_or(rest);
    if !matches!(scheme.as_str(), "http" | "https") || rest.is_empty() {
        return None;
    }
    let url = Url::parse(&format!("{scheme}://{rest}/api/")).ok()?;
    url.host_str().is_some_and(|h| !h.is_empty()).then_some(url)
}

/// The token would cross the network unencrypted: `http://` to anything but
/// this computer.
pub fn is_unencrypted(url: &Url) -> bool {
    url.scheme() == "http" && !matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

/// The server as shown in settings: host and sub-path, without `/api/`.
pub fn server_label(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    let port = url.port().map_or_else(String::new, |p| format!(":{p}"));
    let path = url.path().trim_end_matches('/');
    let path = path.strip_suffix("/api").unwrap_or(path);
    format!("{host}{port}{path}")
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
    ProviderError::Network(format!("Kimai {what}"))
}

/// The first form error in a Kimai validation body
/// (`{"errors":{"children":{"field":{"errors":["…"]}}}}`), named by field.
fn form_error(errors: &Value) -> Option<String> {
    if let Some(first) = errors
        .get("errors")
        .and_then(Value::as_array)
        .and_then(|e| e.first())
        .and_then(Value::as_str)
    {
        return Some(first.to_owned());
    }
    errors
        .get("children")
        .and_then(Value::as_object)?
        .iter()
        .find_map(|(field, child)| form_error(child).map(|m| format!("{field}: {m}")))
}

/// The most useful text of an error body.
fn error_message(status: StatusCode, body: &str) -> String {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let message = v
        .get("message")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .map(str::to_owned);
    match (message, v.get("errors").and_then(form_error)) {
        (Some(m), Some(e)) => format!("{m}: {e}"),
        (m, e) => m
            .or(e)
            .unwrap_or_else(|| status.canonical_reason().unwrap_or("error").to_owned()),
    }
}

/// Maps an error response for operation `op` (e.g. "listing timesheets").
pub(crate) fn failure(
    op: &str,
    status: StatusCode,
    location: Option<&str>,
    body: &str,
) -> ProviderError {
    let code = status.as_u16();
    match code {
        401 => ProviderError::Auth("Kimai rejected the API token".into()),
        403 => ProviderError::Rejected {
            status: code,
            message: format!("Kimai does not permit {op} for your user"),
        },
        // Not Kimai's JSON error: a wrong path or another server.
        404 if !serde_json::from_str::<Value>(body).is_ok_and(|v| v.is_object()) => {
            ProviderError::Rejected {
                status: code,
                message: format!("{op}: not found: {CHECK_URL}"),
            }
        }
        300..=399 => ProviderError::Rejected {
            status: code,
            message: match location {
                Some(to) => format!("the server redirects to {to}: {CHECK_URL}"),
                None => format!("unexpected redirect: {CHECK_URL}"),
            },
        },
        _ => ProviderError::from_status(code, format!("{op}: {}", error_message(status, body))),
    }
}

pub(crate) fn parse<T: DeserializeOwned>(status: StatusCode, text: &str) -> Result<T> {
    serde_json::from_str(text).map_err(|e| ProviderError::Service {
        status: status.as_u16(),
        message: format!("unexpected response (is this a Kimai server?): {e}"),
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

    /// The API root.
    pub fn base(&self) -> Result<&Url> {
        self.base
            .as_ref()
            .ok_or_else(|| ProviderError::Auth("the Kimai server URL is not valid".into()))
    }

    /// `path` (relative, e.g. `users/me`) under the API root.
    pub fn url(&self, path: &str, query: &[(&str, &str)]) -> Result<Url> {
        let mut url = self
            .base()?
            .join(path)
            .map_err(|_| ProviderError::Auth("the Kimai server URL is not valid".into()))?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        Ok(url)
    }

    /// Sends a request for operation `op`; non-2xx responses are errors.
    pub async fn send(
        &self,
        op: &str,
        method: Method,
        url: Url,
        body: Option<&Value>,
    ) -> Result<(StatusCode, String)> {
        let mut req = self
            .http
            .request(method, url)
            .bearer_auth(&self.token)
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

    pub async fn get<T: DeserializeOwned>(&self, op: &str, url: Url) -> Result<T> {
        let (status, text) = self.send(op, Method::GET, url, None).await?;
        parse(status, &text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_base_accepts_common_inputs() {
        for (input, want) in [
            (
                "https://kimai.example.com",
                "https://kimai.example.com/api/",
            ),
            ("kimai.example.com/", "https://kimai.example.com/api/"),
            (
                "https://kimai.example.com///",
                "https://kimai.example.com/api/",
            ),
            ("http://localhost:8091", "http://localhost:8091/api/"),
            (" HTTPS://k.example/api/ ", "https://k.example/api/"),
            // Sub-path installs.
            (
                "https://example.com/kimai",
                "https://example.com/kimai/api/",
            ),
            (
                "https://example.com/tools/kimai/api",
                "https://example.com/tools/kimai/api/",
            ),
        ] {
            assert_eq!(api_base(input).unwrap().as_str(), want, "{input}");
        }
        for bad in ["", "  ", "ftp://x.example", "https://", "https://?x"] {
            assert!(api_base(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn plain_http_is_unencrypted_except_locally() {
        for (input, unencrypted) in [
            ("http://kimai.example.com", true),
            ("http://192.168.1.5:8001", true),
            ("https://kimai.example.com", false),
            ("http://localhost:8091", false),
            ("http://127.0.0.1", false),
            ("http://[::1]:8001", false),
        ] {
            assert_eq!(
                is_unencrypted(&api_base(input).unwrap()),
                unencrypted,
                "{input}"
            );
        }
    }

    #[test]
    fn server_labels() {
        for (input, want) in [
            ("https://kimai.example.com", "kimai.example.com"),
            ("https://example.com/kimai/", "example.com/kimai"),
            ("http://localhost:8091", "localhost:8091"),
        ] {
            assert_eq!(server_label(&api_base(input).unwrap()), want, "{input}");
        }
    }

    #[test]
    fn errors_name_the_operation() {
        let e = failure("listing projects", StatusCode::FORBIDDEN, None, "{}");
        assert_eq!(
            e,
            ProviderError::Rejected {
                status: 403,
                message: "Kimai does not permit listing projects for your user".into()
            }
        );
        let e = failure("x", StatusCode::UNAUTHORIZED, None, "");
        assert!(matches!(e, ProviderError::Auth(_)));
        let e = failure("x", StatusCode::SERVICE_UNAVAILABLE, None, "<html>");
        assert_eq!(
            e,
            ProviderError::Service {
                status: 503,
                message: "x: Service Unavailable".into()
            }
        );
        let e = failure(
            "x",
            StatusCode::FOUND,
            Some("https://k.example/en/login"),
            "",
        );
        assert!(
            e.message()
                .contains("redirects to https://k.example/en/login")
        );
    }

    #[test]
    fn validation_errors_name_the_field() {
        let body = r#"{"code":400,"message":"Validation Failed","errors":{"children":{"begin":{},"project":{"errors":["This value should not be blank."]}}}}"#;
        assert_eq!(
            error_message(StatusCode::BAD_REQUEST, body),
            "Validation Failed: project: This value should not be blank."
        );
        assert_eq!(
            error_message(
                StatusCode::NOT_FOUND,
                r#"{"code":404,"message":"Not found"}"#
            ),
            "Not found"
        );
        assert_eq!(error_message(StatusCode::NOT_FOUND, ""), "Not Found");
    }
}
