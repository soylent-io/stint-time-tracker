//! HTTP helpers shared by provider crates (feature `http`): client defaults,
//! error mapping and server URLs.

use std::time::Duration;

use jiff::{SignedDuration, Timestamp};
use reqwest::header::{HeaderMap, RETRY_AFTER};
use reqwest::{StatusCode, Url};
use serde::de::DeserializeOwned;

use crate::provider::{ProviderError, Result};

/// Shown when a server URL would send credentials unencrypted.
pub const UNENCRYPTED_WARNING: &str = "This server uses plain http://: your API token and time data are sent unencrypted. Finish only if you trust this network; prefer https://.";

/// Request timeout; a timeout counts as a network failure.
pub const TIMEOUT: Duration = Duration::from_secs(30);

/// A client with Stint's defaults: rustls (ring), [`TIMEOUT`], a `stint/<version>`
/// user agent and no redirects (a redirect means a wrong URL, and following
/// it would turn writes into GETs). Android trusts the certificates shipped
/// with the app, other systems their own.
pub fn client() -> reqwest::Client {
    builder()
        .timeout(TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("HTTP client")
}

/// A client for files: follows redirects, but never from https to http, and
/// limits only the wait for the connection and the next bytes. Fails on a
/// Linux system without root certificates.
pub fn download_client() -> reqwest::Result<reqwest::Client> {
    let redirects = reqwest::redirect::Policy::custom(|attempt| {
        let was_secure = attempt
            .previous()
            .last()
            .is_some_and(|u| u.scheme() == "https");
        if was_secure && attempt.url().scheme() != "https" {
            attempt.error("redirect to an unencrypted address")
        } else {
            reqwest::redirect::Policy::default().redirect(attempt)
        }
    });
    builder()
        .connect_timeout(TIMEOUT)
        .read_timeout(TIMEOUT)
        .redirect(redirects)
        .build()
}

fn builder() -> reqwest::ClientBuilder {
    // Process-wide rustls provider; a second install is a no-op error.
    // Deprecated for lacking post-quantum key exchange; kept because aws-lc-rs
    // needs a C/CMake toolchain.
    #[expect(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    let _ = provider.install_default();
    let builder =
        reqwest::Client::builder().user_agent(concat!("stint/", env!("CARGO_PKG_VERSION")));
    #[cfg(target_os = "android")]
    let builder = builder.tls_certs_only(
        webpki_root_certs::TLS_SERVER_ROOT_CERTS
            .iter()
            .filter_map(|der| reqwest::Certificate::from_der(der).ok()),
    );
    builder
}

/// No HTTP response from `service`: DNS, connect, TLS, timeout.
pub fn network_error(service: &str, e: &reqwest::Error) -> ProviderError {
    let what = if e.is_timeout() {
        "timed out"
    } else if e.is_connect() {
        "could not connect"
    } else {
        "request failed"
    };
    ProviderError::Network(format!("{service} {what}"))
}

/// Parses a JSON answer; an unreadable one is a service error whose message
/// starts with `context` (e.g. "unexpected response from Clockify").
pub fn parse_json<T: DeserializeOwned>(status: StatusCode, text: &str, context: &str) -> Result<T> {
    serde_json::from_str(text).map_err(|e| ProviderError::Service {
        status: status.as_u16(),
        message: format!("{context}: {e}"),
    })
}

/// `Retry-After` as a wait from `now`: whole seconds or an HTTP date.
pub fn retry_after(headers: &HeaderMap, now: Timestamp) -> Option<SignedDuration> {
    let value = headers.get(RETRY_AFTER)?.to_str().ok()?.trim();
    if let Ok(secs) = value.parse::<i64>() {
        return Some(SignedDuration::from_secs(secs.max(0)));
    }
    let at = jiff::fmt::rfc2822::parse(value).ok()?.timestamp();
    Some((at - now).max(SignedDuration::ZERO))
}

/// A 429 from `service`, waiting as long as its `Retry-After` says.
pub fn rate_limited(service: &str, headers: &HeaderMap) -> ProviderError {
    ProviderError::RateLimited {
        retry_after: retry_after(headers, Timestamp::now()),
        message: format!("Rate limited by {service}"),
    }
}

/// The API root (`…/<suffix>/`) for a server address as typed: `https://` is
/// added when the scheme is missing, a pasted `/<suffix>` is accepted,
/// sub-paths stay. `None` for anything but an http(s) URL with a host.
pub fn api_base(server: &str, suffix: &str) -> Option<Url> {
    let server = server.trim();
    let (scheme, rest) = server.split_once("://").unwrap_or(("https", server));
    let scheme = scheme.to_ascii_lowercase();
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix(&format!("/{suffix}")).unwrap_or(rest);
    if !matches!(scheme.as_str(), "http" | "https") || rest.is_empty() {
        return None;
    }
    let url = Url::parse(&format!("{scheme}://{rest}/{suffix}/")).ok()?;
    url.host_str().is_some_and(|h| !h.is_empty()).then_some(url)
}

/// Credentials would cross the network unencrypted: `http://` to anything
/// but this computer.
pub fn is_plain_http(url: &Url) -> bool {
    url.scheme() == "http" && !matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

/// [`UNENCRYPTED_WARNING`] for a plain-http server.
pub fn unencrypted_warnings(base: Option<&Url>) -> Vec<String> {
    base.filter(|b| is_plain_http(b))
        .map(|_| UNENCRYPTED_WARNING.to_owned())
        .into_iter()
        .collect()
}

#[cfg(test)]
mod tests {
    use reqwest::header::HeaderValue;

    use super::*;

    fn headers(retry: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(RETRY_AFTER, HeaderValue::from_str(retry).unwrap());
        h
    }

    #[test]
    fn retry_after_reads_seconds_and_dates() {
        let now: Timestamp = "2015-10-21T07:20:00Z".parse().unwrap();
        assert_eq!(
            retry_after(&headers("120"), now),
            Some(SignedDuration::from_secs(120))
        );
        assert_eq!(
            retry_after(&headers("Wed, 21 Oct 2015 07:28:00 GMT"), now),
            Some(SignedDuration::from_mins(8))
        );
        assert_eq!(
            retry_after(&headers("Wed, 21 Oct 2015 07:00:00 GMT"), now),
            Some(SignedDuration::ZERO),
            "a past date: now"
        );
        assert_eq!(retry_after(&headers("soon"), now), None);
        assert_eq!(retry_after(&HeaderMap::new(), now), None);
    }

    #[test]
    fn rate_limited_names_the_service() {
        let ProviderError::RateLimited {
            retry_after,
            message,
        } = rate_limited("Kimai", &headers("30"))
        else {
            panic!()
        };
        assert_eq!(retry_after, Some(SignedDuration::from_secs(30)));
        assert_eq!(message, "Rate limited by Kimai");
    }

    #[test]
    fn unreadable_json_is_a_service_error() {
        let e = parse_json::<u32>(StatusCode::OK, "<html>", "unexpected response").unwrap_err();
        assert!(
            matches!(&e, ProviderError::Service { status: 200, message } if message.starts_with("unexpected response: ")),
            "{e:?}"
        );
        assert_eq!(parse_json::<u32>(StatusCode::OK, "7", "x"), Ok(7));
    }

    #[test]
    fn api_base_accepts_common_inputs() {
        for (input, suffix, want) in [
            (
                "kimai.example.com",
                "api",
                Some("https://kimai.example.com/api/"),
            ),
            (
                "https://kimai.example.com/api/",
                "api",
                Some("https://kimai.example.com/api/"),
            ),
            (
                "HTTP://host:8001/sub",
                "api",
                Some("http://host:8001/sub/api/"),
            ),
            (
                "https://app.solidtime.io/api/v1",
                "api/v1",
                Some("https://app.solidtime.io/api/v1/"),
            ),
            ("ftp://host", "api", None),
            ("https://", "api", None),
            ("", "api", None),
        ] {
            assert_eq!(
                api_base(input, suffix).map(|u| u.to_string()).as_deref(),
                want,
                "{input}"
            );
        }
    }

    #[test]
    fn plain_http_is_only_remote_http() {
        for (server, plain) in [
            ("http://kimai.example.com", true),
            ("http://192.168.1.5:8001/sub", true),
            ("http://[fe80::1]:8001", true),
            ("https://kimai.example.com", false),
            ("kimai.example.com", false),
            ("http://localhost:8091", false),
            ("http://127.0.0.1:8001", false),
            ("http://[::1]:8001", false),
        ] {
            let base = api_base(server, "api");
            assert_eq!(base.as_ref().is_some_and(is_plain_http), plain, "{server}");
            let want: &[&str] = if plain { &[UNENCRYPTED_WARNING] } else { &[] };
            assert_eq!(unencrypted_warnings(base.as_ref()), want, "{server}");
        }
        assert_eq!(unencrypted_warnings(None), Vec::<String>::new());
    }

    #[tokio::test]
    async fn no_response_is_a_network_error() {
        // Port 9 (discard) on this computer: refused at once.
        let e = client()
            .get("http://127.0.0.1:9/")
            .send()
            .await
            .unwrap_err();
        assert!(matches!(
            network_error("Kimai", &e),
            ProviderError::Network(m) if m.starts_with("Kimai ")
        ));
    }
}
