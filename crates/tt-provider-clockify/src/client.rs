//! HTTP client: `X-Api-Key`, error mapping to [`ProviderError`], retries on
//! 429 (rate limited) and `page`/`page-size` paging.

use std::time::Duration;

use reqwest::header::{HeaderMap, RETRY_AFTER};
use reqwest::{Method, StatusCode, Url};
use serde::de::DeserializeOwned;
use serde_json::Value;
use tt_core::provider::{ProviderError, Result};

use crate::wire::ErrorBody;

/// Request timeout; a timeout counts as a network failure.
const TIMEOUT: Duration = Duration::from_secs(30);
/// Retries after a 429 before giving up. Few: on the free plan a 429 means
/// the hourly quota is used up, and the engine retries later anyway.
const MAX_RETRIES: u32 = 2;
/// Longest wait between attempts, in retry units (seconds).
const MAX_WAIT: u32 = 30;
/// Shown when Clockify keeps answering 429.
pub const RATE_LIMITED: &str = "Rate limited by Clockify";
/// Shown when Clockify rejects the API key.
pub const INVALID_KEY: &str = "Invalid Clockify API key";

/// No HTTP response: DNS, connect, TLS, timeout.
fn network(e: &reqwest::Error) -> ProviderError {
    let what = if e.is_timeout() {
        "timed out"
    } else if e.is_connect() {
        "could not connect"
    } else {
        "request failed"
    };
    ProviderError::Network(format!("Clockify {what}"))
}

/// Maps an error response for operation `op` (e.g. "listing projects").
/// A 400 is usually a workspace rule (required project, task or
/// description): Clockify's message is kept verbatim.
pub fn error(op: &str, status: StatusCode, body: &str) -> ProviderError {
    let parsed: ErrorBody = serde_json::from_str(body).unwrap_or_default();
    let message = parsed
        .message
        .filter(|m| !m.trim().is_empty())
        .unwrap_or_else(|| status.canonical_reason().unwrap_or("error").to_owned());
    let code = status.as_u16();
    match code {
        401 => ProviderError::Auth(INVALID_KEY.into()),
        403 => ProviderError::Rejected {
            status: code,
            message: format!("Clockify does not permit {op}: {message}"),
        },
        429 => ProviderError::Service {
            status: code,
            message: RATE_LIMITED.into(),
        },
        400 => ProviderError::Rejected {
            status: code,
            message,
        },
        _ => ProviderError::from_status(code, format!("{op}: {message}")),
    }
}

fn parse<T: DeserializeOwned>(status: StatusCode, text: &str) -> Result<T> {
    serde_json::from_str(text).map_err(|e| ProviderError::Service {
        status: status.as_u16(),
        message: format!("unexpected response from Clockify: {e}"),
    })
}

/// `Retry-After` in whole seconds (the HTTP-date form is not used by Clockify).
fn retry_after(headers: &HeaderMap) -> Option<u32> {
    headers.get(RETRY_AFTER)?.to_str().ok()?.trim().parse().ok()
}

/// Wait before retry `attempt` (0 = first) in retry units: `Retry-After` when
/// given, else 1, 2, 4, 8 …, at most [`MAX_WAIT`]. `None`: Clockify asks for
/// longer than that, so waiting here does not help.
pub fn wait(attempt: u32, retry_after: Option<u32>) -> Option<u32> {
    match retry_after {
        Some(s) if s > MAX_WAIT => None,
        Some(s) => Some(s.max(1)),
        None => Some((1u32 << attempt.min(5)).min(MAX_WAIT)),
    }
}

/// A successful response.
pub struct Response {
    pub status: StatusCode,
    /// The `Last-Page` header of paged lists.
    pub last_page: Option<bool>,
    pub text: String,
}

pub struct Client {
    http: reqwest::Client,
    key: String,
    /// One second; shorter in tests.
    retry_unit: Duration,
}

impl Client {
    pub fn new(key: impl Into<String>) -> Self {
        // Process-wide rustls provider (ring); a second install is a no-op error.
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .user_agent(concat!("stint/", env!("CARGO_PKG_VERSION")))
            // A redirect would turn writes into GETs.
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("HTTP client");
        Self {
            http,
            key: key.into(),
            retry_unit: Duration::from_secs(1),
        }
    }

    /// Scales retry waits (tests use milliseconds).
    #[must_use]
    pub fn with_retry_unit(mut self, unit: Duration) -> Self {
        self.retry_unit = unit;
        self
    }

    /// `path` (relative, e.g. `user`) under an API base.
    pub fn url(base: &str, path: &str, query: &[(&str, &str)]) -> Result<Url> {
        let mut url =
            Url::parse(&format!("{}/{path}", base.trim_end_matches('/'))).map_err(|e| {
                ProviderError::Rejected {
                    status: 0,
                    message: format!("invalid Clockify URL: {e}"),
                }
            })?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        Ok(url)
    }

    /// Sends a request for operation `op`; retries on 429, non-2xx responses
    /// are errors.
    pub async fn send(
        &self,
        op: &str,
        method: Method,
        url: Url,
        body: Option<&Value>,
    ) -> Result<Response> {
        let mut attempt = 0;
        loop {
            let mut req = self
                .http
                .request(method.clone(), url.clone())
                .header("X-Api-Key", &self.key);
            if let Some(b) = body {
                req = req.json(b);
            }
            let resp = req.send().await.map_err(|e| network(&e))?;
            let status = resp.status();
            if status == StatusCode::TOO_MANY_REQUESTS
                && attempt < MAX_RETRIES
                && let Some(units) = wait(attempt, retry_after(resp.headers()))
            {
                tracing::info!(op, attempt, units, "Clockify rate limit; retrying");
                tokio::time::sleep(self.retry_unit * units).await;
                attempt += 1;
                continue;
            }
            let last_page = resp
                .headers()
                .get("Last-Page")
                .and_then(|v| v.to_str().ok())
                .map(|v| v.trim().eq_ignore_ascii_case("true"));
            let text = resp.text().await.map_err(|e| network(&e))?;
            return if status.is_success() {
                Ok(Response {
                    status,
                    last_page,
                    text,
                })
            } else {
                Err(error(op, status, &text))
            };
        }
    }

    /// Sends and parses the JSON answer.
    pub async fn call<T: DeserializeOwned>(
        &self,
        op: &str,
        method: Method,
        url: Url,
        body: Option<&Value>,
    ) -> Result<T> {
        let r = self.send(op, method, url, body).await?;
        parse(r.status, &r.text)
    }

    pub async fn get<T: DeserializeOwned>(&self, op: &str, url: Url) -> Result<T> {
        self.call(op, Method::GET, url, None).await
    }

    /// Every item of a paged list (`page` from 1, `page-size`), until the
    /// `Last-Page` header says so (without it: a short page) or a page is
    /// empty.
    pub async fn get_all<T: DeserializeOwned>(
        &self,
        op: &str,
        base: &str,
        path: &str,
        query: &[(&str, &str)],
        page_size: usize,
    ) -> Result<Vec<T>> {
        let size = page_size.to_string();
        let mut items = Vec::new();
        for page in 1.. {
            let n = page.to_string();
            let mut q = query.to_vec();
            q.extend([("page", n.as_str()), ("page-size", size.as_str())]);
            let r = self
                .send(op, Method::GET, Self::url(base, path, &q)?, None)
                .await?;
            let batch: Vec<T> = parse(r.status, &r.text)?;
            let (empty, short) = (batch.is_empty(), batch.len() < page_size);
            items.extend(batch);
            // Clockify may cap the page size: trust `Last-Page` when sent.
            if empty || r.last_page.unwrap_or(short) {
                break;
            }
        }
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use wiremock::matchers::{header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;

    fn client() -> Client {
        Client::new("key-1").with_retry_unit(Duration::from_millis(1))
    }

    #[tokio::test]
    async fn sends_the_api_key() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/v1/user"))
            .and(header("x-api-key", "key-1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "u"})))
            .expect(1)
            .mount(&server)
            .await;
        let url = Client::url(&format!("{}/api/v1", server.uri()), "user", &[]).unwrap();
        let v: Value = client().get("reading your profile", url).await.unwrap();
        assert_eq!(v["id"], "u");
    }

    #[tokio::test]
    async fn one_rate_limit_is_retried() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "1"))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([])))
            .mount(&server)
            .await;
        let url = Client::url(&server.uri(), "x", &[]).unwrap();
        let v: Value = client().get("listing", url).await.unwrap();
        assert_eq!(v, json!([]));
        assert_eq!(server.received_requests().await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn persistent_rate_limit_gives_up() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(429).set_body_json(json!({"message": "Too many requests"})),
            )
            .mount(&server)
            .await;
        let url = Client::url(&server.uri(), "x", &[]).unwrap();
        let e = client().get::<Value>("listing", url).await.unwrap_err();
        assert_eq!(
            e,
            ProviderError::Service {
                status: 429,
                message: RATE_LIMITED.into()
            }
        );
        assert_eq!(
            server.received_requests().await.unwrap().len(),
            1 + MAX_RETRIES as usize
        );
    }

    #[tokio::test]
    async fn long_retry_after_is_not_waited_for() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "3600"))
            .mount(&server)
            .await;
        let url = Client::url(&server.uri(), "x", &[]).unwrap();
        let e = client().get::<Value>("listing", url).await.unwrap_err();
        assert_eq!(e.message(), RATE_LIMITED);
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }

    #[test]
    fn waits_double_and_honour_retry_after() {
        assert_eq!(
            (0..7).map(|a| wait(a, None)).collect::<Vec<_>>(),
            [1, 2, 4, 8, 16, 30, 30].map(Some)
        );
        assert_eq!(wait(0, Some(7)), Some(7));
        assert_eq!(wait(0, Some(0)), Some(1));
        assert_eq!(wait(0, Some(30)), Some(30));
        assert_eq!(wait(0, Some(31)), None);
    }

    #[tokio::test]
    async fn connect_error_is_network() {
        let url = Client::url("http://127.0.0.1:9/api/v1", "user", &[]).unwrap();
        assert!(
            client()
                .get::<Value>("x", url)
                .await
                .unwrap_err()
                .is_network()
        );
    }

    #[tokio::test]
    async fn paging_follows_last_page() {
        let server = MockServer::start().await;
        for (page, last, n) in [("1", "false", 2), ("2", "true", 1)] {
            Mock::given(method("GET"))
                .and(path("/clients"))
                .and(query_param("page", page))
                .and(query_param("page-size", "2"))
                .respond_with(
                    ResponseTemplate::new(200)
                        .insert_header("Last-Page", last)
                        .set_body_json(vec![json!({"id": page}); n]),
                )
                .mount(&server)
                .await;
        }
        let all: Vec<Value> = client()
            .get_all("listing clients", &server.uri(), "clients", &[], 2)
            .await
            .unwrap();
        assert_eq!(all.len(), 3);
    }

    #[tokio::test]
    async fn paging_trusts_last_page_over_a_short_page() {
        let server = MockServer::start().await;
        for (page, last) in [("1", "false"), ("2", "true")] {
            Mock::given(method("GET"))
                .and(query_param("page", page))
                .respond_with(
                    ResponseTemplate::new(200)
                        .insert_header("Last-Page", last)
                        .set_body_json(vec![json!({}); 1]),
                )
                .mount(&server)
                .await;
        }
        let all: Vec<Value> = client()
            .get_all("x", &server.uri(), "x", &[], 5)
            .await
            .unwrap();
        assert_eq!(all.len(), 2, "a capped page size still reads every page");
    }

    #[tokio::test]
    async fn paging_without_header_stops_on_a_short_page() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(query_param("page", "1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(vec![json!({}); 2]))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(query_param("page", "2"))
            .respond_with(ResponseTemplate::new(200).set_body_json(Vec::<Value>::new()))
            .mount(&server)
            .await;
        let all: Vec<Value> = client()
            .get_all("x", &server.uri(), "x", &[], 2)
            .await
            .unwrap();
        assert_eq!(all.len(), 2);
    }

    #[test]
    fn error_mapping() {
        assert_eq!(
            error("x", StatusCode::UNAUTHORIZED, ""),
            ProviderError::Auth(INVALID_KEY.into())
        );
        assert_eq!(
            error(
                "stopping a timer",
                StatusCode::BAD_REQUEST,
                r#"{"message":"Project is required.","code":501}"#
            ),
            ProviderError::Rejected {
                status: 400,
                message: "Project is required.".into()
            }
        );
        assert_eq!(
            error("listing clients", StatusCode::FORBIDDEN, "{}").message(),
            "Clockify does not permit listing clients: Forbidden"
        );
        assert_eq!(
            error("x", StatusCode::BAD_GATEWAY, "<html>"),
            ProviderError::Service {
                status: 502,
                message: "x: Bad Gateway".into()
            }
        );
    }
}
