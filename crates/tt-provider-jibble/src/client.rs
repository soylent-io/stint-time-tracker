//! HTTP client: client-credentials token (memory only, renewed before it
//! expires and once on 401), error mapping to [`ProviderError`], `OData` paging.

use std::time::{Duration, Instant};

use reqwest::{Method, StatusCode, Url};
use serde::de::DeserializeOwned;
use serde_json::Value;
use tt_core::provider::{ProviderError, Result};

use crate::hosts::Hosts;
use crate::odata::{PAGE, Query};
use crate::wire::{Page, Token};

/// Request timeout; a timeout counts as a network failure.
const TIMEOUT: Duration = Duration::from_secs(30);
/// A token is renewed this long before it expires (Jibble: after 1 hour).
const RENEW_BEFORE: Duration = Duration::from_secs(60);

/// `error.code` of a create whose client-chosen id already exists (HTTP 400).
const DUPLICATE_ID: &str = "entity_save_failed_non_unique";
/// `error.code` of a change to a record that is gone or archived (HTTP 400).
const NOT_FOUND: &str = "not_found";

struct CachedToken {
    value: String,
    /// When to get a new one; `None`: never expires.
    renew_at: Option<Instant>,
}

pub struct Client {
    http: reqwest::Client,
    pub hosts: Hosts,
    id: String,
    secret: String,
    /// Bearer token; the async lock also serializes token requests.
    token: tokio::sync::Mutex<Option<CachedToken>>,
    /// The token holder, readable without awaiting.
    person_id: std::sync::Mutex<Option<String>>,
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
    ProviderError::Network(format!("Jibble {what}"))
}

/// The error for a non-2xx response. Jibble answers 400 for everything;
/// its `error.code` gives gone records 404 and duplicate ids 409.
fn failure(status: StatusCode, body: &str) -> ProviderError {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    match v.pointer("/error/code").and_then(Value::as_str) {
        Some(NOT_FOUND) => ProviderError::from_status(
            404,
            "Jibble no longer has this record (deleted, or no permission to change it)",
        ),
        Some(DUPLICATE_ID) => ProviderError::from_status(409, error_message(status, body, &v)),
        _ => ProviderError::from_status(status.as_u16(), error_message(status, body, &v)),
    }
}

/// The most useful text of an error body (`v`: the body parsed).
pub(crate) fn error_message(status: StatusCode, body: &str, v: &Value) -> String {
    let pick = |v: &Value| {
        ["message", "error_description", "detail", "title", "error"]
            .iter()
            .find_map(|k| v.get(*k).and_then(Value::as_str))
            .map(str::to_owned)
    };
    pick(v)
        // `invalid_input`: one line per field in `details`.
        .or_else(|| v.pointer("/error/details/0").and_then(pick))
        .or_else(|| v.get("error").and_then(pick))
        .or_else(|| {
            (!body.trim().is_empty() && body.len() < 300 && !body.trim_start().starts_with('<'))
                .then(|| body.trim().to_owned())
        })
        .unwrap_or_else(|| status.canonical_reason().unwrap_or("error").to_owned())
}

/// Status and body of a response.
async fn read(resp: reqwest::Response) -> Result<(StatusCode, String)> {
    let status = resp.status();
    let text = resp.text().await.map_err(|e| network(&e))?;
    Ok((status, text))
}

fn parse<T: DeserializeOwned>(status: StatusCode, text: &str) -> Result<T> {
    serde_json::from_str(text).map_err(|e| ProviderError::Service {
        status: status.as_u16(),
        message: format!("unexpected response: {e}"),
    })
}

impl Client {
    pub fn new(hosts: Hosts, id: impl Into<String>, secret: impl Into<String>) -> Self {
        // Process-wide rustls provider (ring); a second install is a no-op error.
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .user_agent(concat!("stint/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("HTTP client");
        Self {
            http,
            hosts,
            id: id.into(),
            secret: secret.into(),
            token: tokio::sync::Mutex::new(None),
            person_id: std::sync::Mutex::new(None),
        }
    }

    /// The person the credentials belong to, once authenticated.
    pub fn person_id(&self) -> Option<String> {
        self.person_id.lock().unwrap().clone()
    }

    async fn authenticate(&self) -> Result<CachedToken> {
        let resp = self
            .http
            .post(self.hosts.token_url())
            .form(&[
                ("grant_type", "client_credentials"),
                ("client_id", &self.id),
                ("client_secret", &self.secret),
            ])
            .send()
            .await
            .map_err(|e| network(&e))?;
        let (status, body) = read(resp).await?;
        if !status.is_success() {
            let v = serde_json::from_str(&body).unwrap_or(Value::Null);
            let message = error_message(status, &body, &v);
            // The token endpoint answers 400 `invalid_client` for wrong credentials.
            return Err(
                if status == StatusCode::BAD_REQUEST || status == StatusCode::UNAUTHORIZED {
                    ProviderError::Auth(format!(
                        "Jibble rejected the client ID or secret ({message})"
                    ))
                } else {
                    ProviderError::from_status(status.as_u16(), message)
                },
            );
        }
        let token: Token = parse(status, &body)?;
        *self.person_id.lock().unwrap() = Some(token.person_id);
        let renew_at = token.expires_in.and_then(|s| {
            Instant::now().checked_add(Duration::from_secs(s).saturating_sub(RENEW_BEFORE))
        });
        Ok(CachedToken {
            value: token.access_token,
            renew_at,
        })
    }

    /// The bearer token, authenticating when there is none; returns the person id.
    pub async fn person(&self) -> Result<String> {
        self.token().await?;
        Ok(self.person_id().unwrap_or_default())
    }

    async fn token(&self) -> Result<String> {
        let mut guard = self.token.lock().await;
        if let Some(t) = guard
            .as_ref()
            .filter(|t| t.renew_at.is_none_or(|at| Instant::now() < at))
        {
            return Ok(t.value.clone());
        }
        Ok(guard.insert(self.authenticate().await?).value.clone())
    }

    async fn send_once(
        &self,
        token: &str,
        method: &Method,
        url: &Url,
        body: Option<&Value>,
    ) -> Result<(StatusCode, String)> {
        let mut req = self
            .http
            .request(method.clone(), url.clone())
            .bearer_auth(token);
        if let Some(b) = body {
            req = req.json(b);
        }
        read(req.send().await.map_err(|e| network(&e))?).await
    }

    /// Sends a request; on 401 gets a new token once and retries. Non-2xx
    /// responses are errors.
    async fn send(
        &self,
        method: Method,
        url: Url,
        body: Option<Value>,
    ) -> Result<(StatusCode, String)> {
        let (mut status, mut text) = self
            .send_once(&self.token().await?, &method, &url, body.as_ref())
            .await?;
        if status == StatusCode::UNAUTHORIZED {
            *self.token.lock().await = None;
            (status, text) = self
                .send_once(&self.token().await?, &method, &url, body.as_ref())
                .await?;
        }
        if status.is_success() {
            Ok((status, text))
        } else {
            Err(failure(status, &text))
        }
    }

    /// An empty body (204, e.g. `LatestTimeEntry` without punches) reads as `null`.
    pub async fn get<T: DeserializeOwned>(&self, url: Url) -> Result<T> {
        let (status, text) = self.send(Method::GET, url, None).await?;
        let text = if text.trim().is_empty() {
            "null"
        } else {
            &text
        };
        parse(status, text)
    }

    /// Every item of a collection, page by page.
    pub async fn get_all<T: DeserializeOwned>(&self, query: Query) -> Result<Vec<T>> {
        let mut items = Vec::new();
        let mut skip = 0;
        loop {
            let page: Page<T> = self.get(query.clone().page(skip).url()).await?;
            let n = page.value.len();
            items.extend(page.value);
            if n < PAGE as usize {
                return Ok(items);
            }
            skip += PAGE;
        }
    }

    /// Creates a record whose id the client chose. A retry after a lost
    /// response gets [`DUPLICATE_ID`] (409) for the existing id: counts as created.
    pub async fn create(&self, url: Url, body: Value) -> Result<Value> {
        match self.send(Method::POST, url, Some(body)).await {
            Ok((_, text)) => Ok(serde_json::from_str(&text).unwrap_or(Value::Null)),
            Err(ProviderError::Rejected { status: 409, .. }) => {
                tracing::info!(
                    "Jibble already has this record; treating the retried create as done"
                );
                Ok(Value::Null)
            }
            Err(e) => Err(e),
        }
    }

    pub async fn patch(&self, url: Url, body: Value) -> Result<()> {
        self.send(Method::PATCH, url, Some(body)).await.map(drop)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use wiremock::matchers::{body_string_contains, header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;

    fn token_expiring(n: u32, expires_in: u64) -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_json(json!({
            "access_token": format!("tok-{n}"), "expires_in": expires_in, "token_type": "Bearer",
            "scope": "api1", "organizationId": "org-1", "personId": "person-1"
        }))
    }

    fn token(n: u32) -> ResponseTemplate {
        token_expiring(n, 3600)
    }

    /// A server answering token requests with `tok-1`, and a client for it.
    async fn server() -> (MockServer, Client) {
        let server = MockServer::start().await;
        let client = Client::new(Hosts::local(&server.uri()), "id", "secret");
        (server, client)
    }

    async fn with_token(server: &MockServer) {
        Mock::given(method("POST"))
            .and(path("/connect/token"))
            .respond_with(token(1))
            .mount(server)
            .await;
    }

    #[tokio::test]
    async fn token_success_is_cached() {
        let (server, client) = server().await;
        Mock::given(method("POST"))
            .and(path("/connect/token"))
            .and(body_string_contains("grant_type=client_credentials"))
            .respond_with(token(1))
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(client.person().await.unwrap(), "person-1");
        assert_eq!(client.person_id().as_deref(), Some("person-1"));
        assert_eq!(client.token().await.unwrap(), "tok-1");
    }

    #[tokio::test]
    async fn token_is_renewed_before_it_expires() {
        let (server, client) = server().await;
        // Expires within the renewal margin: every use gets a new token.
        Mock::given(method("POST"))
            .and(path("/connect/token"))
            .respond_with(token_expiring(1, 30))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/connect/token"))
            .respond_with(token(2))
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(client.token().await.unwrap(), "tok-1");
        assert_eq!(client.token().await.unwrap(), "tok-2");
        assert_eq!(client.token().await.unwrap(), "tok-2", "cached for an hour");
    }

    #[tokio::test]
    async fn invalid_credentials_are_auth_errors() {
        let (server, client) = server().await;
        Mock::given(method("POST"))
            .and(path("/connect/token"))
            .respond_with(
                ResponseTemplate::new(400).set_body_json(json!({"error": "invalid_client"})),
            )
            .mount(&server)
            .await;
        let e = client.person().await.unwrap_err();
        assert!(
            matches!(&e, ProviderError::Auth(m) if m.contains("invalid_client")),
            "{e:?}"
        );
    }

    #[tokio::test]
    async fn expired_token_is_refreshed_once() {
        let (server, client) = server().await;
        Mock::given(method("POST"))
            .and(path("/connect/token"))
            .respond_with(token(1))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/connect/token"))
            .respond_with(token(2))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v1/Clients"))
            .and(header("authorization", "Bearer tok-1"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v1/Clients"))
            .and(header("authorization", "Bearer tok-2"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"value": []})))
            .mount(&server)
            .await;
        let v: Value = client
            .get(Query::new(&client.hosts.workspace, "Clients").url())
            .await
            .unwrap();
        assert_eq!(v, json!({"value": []}));
    }

    #[tokio::test]
    async fn second_401_is_auth_error() {
        let (server, client) = server().await;
        Mock::given(method("POST"))
            .and(path("/connect/token"))
            .respond_with(token(1))
            .expect(2)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v1/Clients"))
            .respond_with(
                ResponseTemplate::new(401).set_body_json(json!({"message": "token revoked"})),
            )
            .mount(&server)
            .await;
        let e = client
            .get::<Value>(Query::new(&client.hosts.workspace, "Clients").url())
            .await
            .unwrap_err();
        assert_eq!(e, ProviderError::Auth("token revoked".into()));
    }

    #[tokio::test]
    async fn connect_error_is_network() {
        let client = Client::new(Hosts::local("http://127.0.0.1:9"), "id", "secret");
        assert!(client.person().await.unwrap_err().is_network());
    }

    #[tokio::test]
    async fn duplicate_id_counts_only_for_creates() {
        let (server, client) = server().await;
        with_token(&server).await;
        let body = json!({"error": {"code": DUPLICATE_ID, "message": "exists", "target": "Id"}});
        Mock::given(path("/v1/TimeEntries"))
            .respond_with(ResponseTemplate::new(400).set_body_json(body))
            .mount(&server)
            .await;
        let url = Query::new(&client.hosts.tracking, "TimeEntries").url();
        assert_eq!(client.create(url.clone(), json!({})).await, Ok(Value::Null));
        assert_eq!(
            client.patch(url, json!({})).await,
            Err(ProviderError::Rejected {
                status: 409,
                message: "exists".into()
            })
        );
    }

    #[tokio::test]
    async fn empty_body_reads_as_null() {
        let (server, client) = server().await;
        with_token(&server).await;
        Mock::given(path("/v1/Clients"))
            .respond_with(ResponseTemplate::new(204))
            .mount(&server)
            .await;
        let v: Value = client
            .get(Query::new(&client.hosts.workspace, "Clients").url())
            .await
            .unwrap();
        assert_eq!(v, Value::Null);
    }

    #[tokio::test]
    async fn paging_reads_all_pages() {
        let (server, client) = server().await;
        with_token(&server).await;
        let full: Vec<Value> = (0..100)
            .map(|i| json!({"id": i.to_string(), "name": "x"}))
            .collect();
        Mock::given(method("GET"))
            .and(path("/v1/Clients"))
            .and(query_param("$skip", "0"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"value": full})))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v1/Clients"))
            .and(query_param("$skip", "100"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({"value": [{"id": "last", "name": "y"}]})),
            )
            .mount(&server)
            .await;
        let all: Vec<crate::wire::Named> = client
            .get_all(Query::new(&client.hosts.workspace, "Clients"))
            .await
            .unwrap();
        assert_eq!(all.len(), 101);
    }

    fn msg(status: StatusCode, body: &str) -> String {
        error_message(
            status,
            body,
            &serde_json::from_str(body).unwrap_or(Value::Null),
        )
    }

    #[test]
    fn error_messages() {
        assert_eq!(
            msg(
                StatusCode::BAD_REQUEST,
                r#"{"error":{"code":"x","message":"Pay period is locked"}}"#
            ),
            "Pay period is locked"
        );
        assert_eq!(
            msg(
                StatusCode::BAD_REQUEST,
                r#"{"error":{"code":"invalid_input","details":[{"code":"","message":"The Platform field is required.","target":"Platform"}],"message":"Platform:\nThe Platform field is required.\n"}}"#
            ),
            "The Platform field is required."
        );
        assert_eq!(
            msg(StatusCode::BAD_REQUEST, r#"{"message":"Selfie required"}"#),
            "Selfie required"
        );
        assert_eq!(
            msg(StatusCode::BAD_REQUEST, r#"{"error":"invalid_client"}"#),
            "invalid_client"
        );
        assert_eq!(
            msg(StatusCode::BAD_GATEWAY, "<html>bad</html>"),
            "Bad Gateway"
        );
        assert_eq!(msg(StatusCode::BAD_REQUEST, "plain text"), "plain text");
    }
}
