//! The OpenAI client (PLAN §5 `provider`). M1 builds the pooled client and the
//! key check; M5 adds streaming answers, warm-up and per-request timing
//! (`stream`), the provider trait and timing record (`llm`), and a simulated
//! provider (`sim`).
//!
//! The key check is the free `GET /v1/models` call (it lists the models the
//! key can use; it costs nothing). Tests never reach the real API: they point
//! the client at a local stub. A base-URL override from the environment
//! (`BRAINCUE_TEST_PROVIDER_URL`) is honoured ONLY for loopback addresses, so a
//! stray variable can never send the key anywhere else.

pub mod llm;
pub mod sim;
pub mod stream;

use crate::{CoreError, Result};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use ts_rs::TS;

pub const OPENAI_BASE: &str = "https://api.openai.com";
pub const TEST_URL_ENV: &str = "BRAINCUE_TEST_PROVIDER_URL";

/// The result of checking a key, as the UI sees it (no key, no secrets).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub enum KeyCheck {
    /// The key works; `models` is how many models it can use.
    Valid { models: u32 },
    /// The provider rejected the key (401/403).
    Invalid,
    /// No answer from the provider (offline, DNS, timeout).
    Unreachable { reason: String },
    /// Any other HTTP status.
    Unexpected { status: u16 },
}

#[derive(Deserialize)]
struct ModelList {
    data: Vec<serde_json::Value>,
}

#[derive(Clone)]
pub struct OpenAi {
    base: String,
    http: reqwest::Client,
}

impl OpenAi {
    /// A pooled HTTP/2 client (rustls). One per app; it keeps connections warm.
    pub fn new(base: &str) -> Result<OpenAi> {
        let http = reqwest::Client::builder()
            .use_rustls_tls()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .pool_idle_timeout(Duration::from_secs(90))
            .build()
            .map_err(|e| CoreError::Network(e.to_string()))?;
        Ok(OpenAi {
            base: base.trim_end_matches('/').to_string(),
            http,
        })
    }

    /// The real API, or a LOOPBACK stub named by `BRAINCUE_TEST_PROVIDER_URL`.
    pub fn from_env() -> Result<OpenAi> {
        match std::env::var(TEST_URL_ENV) {
            Ok(url) if is_loopback(&url) => OpenAi::new(&url),
            _ => OpenAi::new(OPENAI_BASE),
        }
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    /// The free models call.
    pub async fn check_key(&self, key: &str) -> KeyCheck {
        let res = self
            .http
            .get(format!("{}/v1/models", self.base))
            .bearer_auth(key)
            .send()
            .await;
        match res {
            Err(e) => KeyCheck::Unreachable { reason: short(&e) },
            Ok(r) => match r.status().as_u16() {
                200 => match r.json::<ModelList>().await {
                    Ok(list) => KeyCheck::Valid {
                        models: list.data.len() as u32,
                    },
                    Err(_) => KeyCheck::Unexpected { status: 200 },
                },
                401 | 403 => KeyCheck::Invalid,
                s => KeyCheck::Unexpected { status: s },
            },
        }
    }
}

/// Only http(s)://127.0.0.1, ://localhost or ://[::1], any port, and no user
/// info. Parsed with the same URL parser reqwest uses, so the host checked
/// here is the host the request goes to (`http://localhost:80@evil.example`
/// is a request to evil.example). The parser normalizes hosts (lower case,
/// canonical IPv4, bracketed IPv6), so the comparison is exact.
pub fn is_loopback(url: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(url) else {
        return false;
    };
    if !matches!(u.scheme(), "http" | "https") || !u.username().is_empty() || u.password().is_some() {
        return false;
    }
    matches!(u.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
}

fn short(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        "timed out".into()
    } else if e.is_connect() {
        "could not connect".into()
    } else {
        "request failed".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn valid_key_counts_models_and_sends_the_bearer() {
        let stub = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/models"))
            .and(header("authorization", "Bearer sk-good"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({ "object": "list", "data": [{ "id": "a" }, { "id": "b" }] })),
            )
            .expect(1)
            .mount(&stub)
            .await;
        let c = OpenAi::new(&stub.uri()).unwrap();
        assert_eq!(c.check_key("sk-good").await, KeyCheck::Valid { models: 2 });
    }

    #[tokio::test]
    async fn rejected_key_is_invalid() {
        let stub = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/models"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&stub)
            .await;
        let c = OpenAi::new(&stub.uri()).unwrap();
        assert_eq!(c.check_key("sk-bad").await, KeyCheck::Invalid);
    }

    #[tokio::test]
    async fn other_status_is_unexpected() {
        let stub = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/models"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&stub)
            .await;
        let c = OpenAi::new(&stub.uri()).unwrap();
        assert_eq!(c.check_key("sk").await, KeyCheck::Unexpected { status: 500 });
    }

    #[tokio::test]
    async fn nothing_listening_is_unreachable() {
        // A port nothing listens on (bound then dropped).
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        let c = OpenAi::new(&format!("http://127.0.0.1:{port}")).unwrap();
        assert!(matches!(c.check_key("sk").await, KeyCheck::Unreachable { .. }));
    }

    #[test]
    fn the_env_override_is_loopback_only() {
        assert!(is_loopback("http://127.0.0.1:5000"));
        assert!(is_loopback("http://localhost:1/x"));
        assert!(is_loopback("http://[::1]:8080"));
        assert!(!is_loopback("https://api.openai.com"));
        assert!(!is_loopback("http://127.0.0.1.evil.example:80"));
        assert!(!is_loopback("http://localhost.evil.example"));
        assert!(!is_loopback("ftp://127.0.0.1"));
        assert!(!is_loopback("127.0.0.1:5000"));
        // User info: the real host is after the @ (M1 review).
        assert!(!is_loopback("http://localhost:80@evil.example"));
        assert!(!is_loopback("http://127.0.0.1@evil.example"));
        assert!(!is_loopback("http://user:pw@localhost:1"));
        assert!(!is_loopback("http://:pw@localhost:1"));
        assert!(!is_loopback("http://[::1]@evil.example"));
        // Other forms of the same hosts.
        assert!(!is_loopback("http://0x7f.1@evil.example"));
        assert!(!is_loopback("http://localhost./"));
        assert!(is_loopback("https://LOCALHOST:443/v"));
        // Whatever the guard accepts, the request's URL keeps that host.
        for ok in [
            "http://localhost:1#@evil.example",
            "http://localhost:1?@evil.example",
            "http://localhost:1\\@evil.example",
        ] {
            assert!(is_loopback(ok), "{ok}");
            let full = reqwest::Url::parse(&format!("{ok}/v1/models")).unwrap();
            assert_eq!(full.host_str(), Some("localhost"), "{ok}");
        }
    }
}
