//! Streaming answers from OpenAI's Responses API over one pooled, kept-alive
//! HTTP/2 connection (rustls), with a timing record for every request.
//!
//! Endpoint: the Responses API — OpenAI's current API for its models, the one
//! 2.x streamed from (`response.output_text.delta`). It takes
//! `reasoning.effort` for the fast reasoning models, and `store: false` keeps
//! answers off OpenAI's side.
//!
//! Connection evidence: a connector layer times every new TCP+TLS connect. A
//! request whose headers arrived with no connect started inside its window is
//! recorded as `Reused`; one with a connect inside it, as `New` with the
//! connect time. With two requests in flight at once, a connect is attributed
//! to whichever window holds it, so this is inference from timing, not a
//! socket-level fact.

use super::llm::{
    estimate_tokens, first_sentence_end, Connection, FailReason, LlmEvent, LlmProvider, LlmRequest, Outcome,
    RequestTiming, Usage,
};
use crate::clock::SessionClock;
use crate::{CoreError, Result};
use futures_util::StreamExt;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

/// Fast reasoning models take the lowest effort on live paths (2.x lesson);
/// others take no `reasoning` field at all.
pub fn reasoning_effort(model: &str) -> Option<&'static str> {
    match model {
        "gpt-6-luna" | "gpt-6.1-terra" => Some("none"),
        _ => None,
    }
}

/// Every new connection's start and duration, recorded by the layer below.
type ConnectLog = Arc<Mutex<Vec<(Instant, Duration)>>>;

#[derive(Clone)]
struct ConnectTiming {
    log: ConnectLog,
}

impl<S> tower_layer::Layer<S> for ConnectTiming {
    type Service = ConnectTimingService<S>;
    fn layer(&self, inner: S) -> Self::Service {
        ConnectTimingService {
            inner,
            log: self.log.clone(),
        }
    }
}

#[derive(Clone)]
struct ConnectTimingService<S> {
    inner: S,
    log: ConnectLog,
}

impl<S, Req> tower_service::Service<Req> for ConnectTimingService<S>
where
    S: tower_service::Service<Req>,
    S::Future: Send + 'static,
    S::Response: Send + 'static,
    S::Error: Send + 'static,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future =
        std::pin::Pin<Box<dyn std::future::Future<Output = std::result::Result<S::Response, S::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<std::result::Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: Req) -> Self::Future {
        let start = Instant::now();
        let fut = self.inner.call(req);
        let log = self.log.clone();
        Box::pin(async move {
            let r = fut.await;
            if r.is_ok() {
                if let Ok(mut l) = log.lock() {
                    l.push((start, start.elapsed()));
                    let n = l.len();
                    if n > 64 {
                        l.drain(..n - 64);
                    }
                }
            }
            r
        })
    }
}

/// The streaming client. One per session (it holds the key in memory for the
/// session; the key never leaves the core).
pub struct OpenAiStream {
    base: String,
    key: String,
    http: reqwest::Client,
    connects: ConnectLog,
    last_warm: Mutex<Option<Instant>>,
    clock: SessionClock,
}

pub const WARM_EVERY: Duration = Duration::from_secs(10);
const FIRST_BYTE_TIMEOUT: Duration = Duration::from_secs(20);
const IDLE_TIMEOUT: Duration = Duration::from_secs(20);

impl OpenAiStream {
    pub fn new(base: &str, key: String, clock: SessionClock) -> Result<OpenAiStream> {
        let connects: ConnectLog = Arc::default();
        let http = reqwest::Client::builder()
            .use_rustls_tls()
            .connect_timeout(Duration::from_secs(5))
            .pool_idle_timeout(Duration::from_secs(90))
            .pool_max_idle_per_host(4)
            .tcp_keepalive(Duration::from_secs(30))
            .http2_keep_alive_interval(Duration::from_secs(20))
            .http2_keep_alive_while_idle(true)
            .connector_layer(ConnectTiming { log: connects.clone() })
            .build()
            .map_err(|e| CoreError::Network(e.to_string()))?;
        Ok(OpenAiStream {
            base: base.trim_end_matches('/').to_string(),
            key,
            http,
            connects,
            last_warm: Mutex::new(None),
            clock,
        })
    }

    pub fn body(req: &LlmRequest) -> serde_json::Value {
        let mut b = serde_json::json!({
            "model": req.model,
            "input": [
                { "role": "system", "content": req.system },
                { "role": "user", "content": req.user },
            ],
            "stream": true,
            "store": false,
            "max_output_tokens": req.max_output_tokens,
        });
        if let Some(effort) = reasoning_effort(&req.model) {
            b["reasoning"] = serde_json::json!({ "effort": effort });
        }
        b
    }
}

fn fail_for_status(status: u16) -> FailReason {
    match status {
        401 | 403 => FailReason::Auth,
        429 => FailReason::RateLimit,
        404 | 400 => FailReason::Model,
        _ => FailReason::Http,
    }
}

fn fail_for_error(e: &reqwest::Error) -> FailReason {
    if e.is_timeout() {
        FailReason::Timeout
    } else {
        FailReason::Network
    }
}

impl LlmProvider for OpenAiStream {
    fn stream(&self, req: LlmRequest, cancel: CancellationToken) -> mpsc::Receiver<LlmEvent> {
        let (tx, rx) = mpsc::channel(64);
        let url = format!("{}/v1/responses", self.base);
        let body = Self::body(&req);
        let http = self.http.clone();
        let key = self.key.clone();
        let clock = self.clock;
        let me = OpenAiStreamRef {
            connects: self.connects.clone(),
        };
        let input_estimate = estimate_tokens(&req.system) + estimate_tokens(&req.user);
        tokio::spawn(async move {
            let mut t = RequestTiming::new(&req, &clock);
            let queued = Instant::now();
            let send = http.post(&url).bearer_auth(&key).json(&body).send();
            let resp = tokio::select! {
                _ = cancel.cancelled() => {
                    t.outcome = Outcome::Cancelled { streaming: false };
                    t.usage = Usage { input_tokens: input_estimate, estimated: true, ..Usage::default() };
                    t.end_ms = clock.now_ms();
                    let _ = tx.send(LlmEvent::End(t)).await;
                    return;
                }
                r = tokio::time::timeout(FIRST_BYTE_TIMEOUT, send) => r,
            };
            let resp = match resp {
                Err(_) => Err(FailReason::Timeout),
                Ok(Err(e)) => Err(fail_for_error(&e)),
                Ok(Ok(r)) => Ok(r),
            };
            let resp = match resp {
                Ok(r) => r,
                Err(reason) => {
                    t.outcome = Outcome::Failed { reason };
                    t.end_ms = clock.now_ms();
                    let _ = tx.send(LlmEvent::End(t)).await;
                    return;
                }
            };
            let headers_at = Instant::now();
            t.headers_ms = Some(clock.now_ms());
            t.connection = me.connection_for(queued, headers_at);
            t.status = Some(resp.status().as_u16());
            t.provider_reported_ms = resp
                .headers()
                .get("openai-processing-ms")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse().ok());
            if !resp.status().is_success() {
                t.outcome = Outcome::Failed {
                    reason: fail_for_status(resp.status().as_u16()),
                };
                t.end_ms = clock.now_ms();
                let _ = tx.send(LlmEvent::End(t)).await;
                return;
            }

            let mut bytes = resp.bytes_stream();
            let mut buf = String::new();
            let mut text = String::new();
            let mut finished = false;
            loop {
                let next = tokio::select! {
                    _ = cancel.cancelled() => {
                        t.outcome = Outcome::Cancelled { streaming: !text.is_empty() };
                        break;
                    }
                    n = tokio::time::timeout(IDLE_TIMEOUT, bytes.next()) => n,
                };
                let chunk = match next {
                    Err(_) => {
                        t.outcome = Outcome::Failed {
                            reason: FailReason::Timeout,
                        };
                        break;
                    }
                    Ok(None) => {
                        finished = true;
                        break;
                    }
                    Ok(Some(Err(e))) => {
                        t.outcome = Outcome::Failed {
                            reason: fail_for_error(&e),
                        };
                        break;
                    }
                    Ok(Some(Ok(c))) => c,
                };
                buf.push_str(&String::from_utf8_lossy(&chunk));
                // Server-sent events are separated by a blank line.
                while let Some(pos) = buf.find("\n\n") {
                    let event: String = buf.drain(..pos + 2).collect();
                    let data: String = event
                        .lines()
                        .filter_map(|l| l.strip_prefix("data:"))
                        .map(|l| l.trim_start())
                        .collect::<Vec<_>>()
                        .join("\n");
                    if data.is_empty() || data == "[DONE]" {
                        continue;
                    }
                    if t.first_event_ms.is_none() {
                        t.first_event_ms = Some(clock.now_ms());
                    }
                    let Ok(v) = serde_json::from_str::<serde_json::Value>(&data) else {
                        t.outcome = Outcome::Failed {
                            reason: FailReason::Parse,
                        };
                        finished = true;
                        break;
                    };
                    match v["type"].as_str().unwrap_or("") {
                        "response.output_text.delta" => {
                            let d = v["delta"].as_str().unwrap_or("");
                            if d.is_empty() {
                                continue;
                            }
                            let now = clock.now_ms();
                            t.first_token_ms.get_or_insert(now);
                            text.push_str(d);
                            if t.first_sentence_ms.is_none() && first_sentence_end(&text).is_some() {
                                t.first_sentence_ms = Some(now);
                            }
                            if tx.send(LlmEvent::Delta(d.to_string())).await.is_err() {
                                // The engine dropped the stream: same as cancel.
                                t.outcome = Outcome::Cancelled { streaming: true };
                                finished = true;
                                break;
                            }
                        }
                        "response.completed" | "response.incomplete" => {
                            let u = &v["response"]["usage"];
                            t.usage = Usage {
                                input_tokens: u["input_tokens"].as_u64().unwrap_or(0) as u32,
                                cached_input_tokens: u["input_tokens_details"]["cached_tokens"].as_u64().unwrap_or(0)
                                    as u32,
                                output_tokens: u["output_tokens"].as_u64().unwrap_or(0) as u32,
                                estimated: false,
                            };
                            t.service_tier = v["response"]["service_tier"].as_str().map(str::to_string);
                        }
                        "response.failed" | "error" => {
                            t.outcome = Outcome::Failed {
                                reason: FailReason::Model,
                            };
                            finished = true;
                            break;
                        }
                        _ => {}
                    }
                }
                if finished && !matches!(t.outcome, Outcome::Done) {
                    break;
                }
            }
            if matches!(t.outcome, Outcome::Done) {
                if text.trim().is_empty() {
                    t.outcome = Outcome::Failed {
                        reason: FailReason::Empty,
                    };
                } else if t.first_sentence_ms.is_none() {
                    // The whole answer was one sentence: it is complete now.
                    t.first_sentence_ms = Some(clock.now_ms());
                }
            }
            if t.usage == Usage::default() {
                t.usage = Usage {
                    input_tokens: input_estimate,
                    cached_input_tokens: 0,
                    output_tokens: estimate_tokens(&text),
                    estimated: true,
                };
            }
            let _ = finished;
            t.end_ms = clock.now_ms();
            let _ = tx.send(LlmEvent::End(t)).await;
        });
        rx
    }

    /// The free models call, at most every [`WARM_EVERY`], to open or keep
    /// the connection when the other side starts speaking. No content.
    fn warm(&self) {
        {
            let Ok(mut last) = self.last_warm.lock() else { return };
            if last.is_some_and(|l| l.elapsed() < WARM_EVERY) {
                return;
            }
            *last = Some(Instant::now());
        }
        let req = self.http.get(format!("{}/v1/models", self.base)).bearer_auth(&self.key);
        tokio::spawn(async move {
            let _ = tokio::time::timeout(Duration::from_secs(10), req.send()).await;
        });
    }
}

/// The part of the client the request task needs (no key).
struct OpenAiStreamRef {
    connects: ConnectLog,
}

impl OpenAiStreamRef {
    fn connection_for(&self, queued: Instant, headers: Instant) -> Connection {
        let log = self.connects.lock().map(|l| l.clone()).unwrap_or_default();
        match log.iter().rev().find(|(s, d)| *s >= queued && *s + *d <= headers) {
            Some((_, d)) => Connection::New {
                connect_ms: d.as_secs_f64() * 1000.0,
            },
            None => Connection::Reused,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::llm::Purpose;
    use super::*;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn req(id: u64) -> LlmRequest {
        LlmRequest {
            id,
            purpose: Purpose::Fresh,
            model: "gpt-6-luna".into(),
            system: "sys".into(),
            user: "Why Acme?".into(),
            max_output_tokens: 200,
        }
    }

    fn sse(deltas: &[&str]) -> String {
        let mut s = String::new();
        s.push_str("event: response.created\ndata: {\"type\":\"response.created\"}\n\n");
        for d in deltas {
            s.push_str(&format!(
                "event: response.output_text.delta\ndata: {}\n\n",
                serde_json::json!({"type":"response.output_text.delta","delta":d})
            ));
        }
        s.push_str("event: response.completed\ndata: {\"type\":\"response.completed\",\"response\":{\"service_tier\":\"default\",\"usage\":{\"input_tokens\":120,\"input_tokens_details\":{\"cached_tokens\":64},\"output_tokens\":9}}}\n\n");
        s
    }

    async fn collect(mut rx: mpsc::Receiver<LlmEvent>) -> (String, RequestTiming) {
        let mut text = String::new();
        while let Some(e) = rx.recv().await {
            match e {
                LlmEvent::Delta(d) => text.push_str(&d),
                LlmEvent::End(t) => return (text, t),
            }
        }
        panic!("no End");
    }

    #[tokio::test]
    async fn streams_text_and_records_every_timing() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/responses"))
            .and(header("authorization", "Bearer sk-test"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "text/event-stream")
                    .insert_header("openai-processing-ms", "312")
                    .set_body_string(sse(&["I chose Acme ", "because of payments. ", "And scale."])),
            )
            .expect(2)
            .mount(&server)
            .await;
        let c = OpenAiStream::new(&server.uri(), "sk-test".into(), SessionClock::start()).unwrap();
        let (text, t) = collect(c.stream(req(1), CancellationToken::new())).await;
        assert_eq!(text, "I chose Acme because of payments. And scale.");
        assert_eq!(t.outcome, Outcome::Done);
        assert_eq!(t.status, Some(200));
        assert_eq!(t.provider_reported_ms, Some(312));
        assert!(matches!(t.connection, Connection::New { .. }), "{:?}", t.connection);
        assert!(t.headers_ms.is_some() && t.first_event_ms.is_some() && t.first_token_ms.is_some());
        assert!(t.first_sentence_ms.is_some());
        assert_eq!(
            t.usage,
            Usage {
                input_tokens: 120,
                cached_input_tokens: 64,
                output_tokens: 9,
                estimated: false
            }
        );
        assert_eq!(t.service_tier.as_deref(), Some("default"));
        assert!(t.queued_ms <= t.headers_ms.unwrap() && t.headers_ms.unwrap() <= t.first_token_ms.unwrap());
        // The second request reuses the pooled connection.
        let (_, t2) = collect(c.stream(req(2), CancellationToken::new())).await;
        assert_eq!(t2.connection, Connection::Reused);
    }

    #[tokio::test]
    async fn sends_the_responses_body_with_effort_and_no_storage() {
        let b = OpenAiStream::body(&req(1));
        assert_eq!(b["stream"], true);
        assert_eq!(b["store"], false);
        assert_eq!(b["reasoning"]["effort"], "none");
        assert_eq!(b["input"][1]["content"], "Why Acme?");
        let mut r = req(1);
        r.model = "gpt-4.1-mini".into();
        assert!(OpenAiStream::body(&r).get("reasoning").is_none());
    }

    #[tokio::test]
    async fn failures_are_recorded_with_a_code() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;
        let c = OpenAiStream::new(&server.uri(), "sk-bad".into(), SessionClock::start()).unwrap();
        let (text, t) = collect(c.stream(req(1), CancellationToken::new())).await;
        assert!(text.is_empty());
        assert_eq!(
            t.outcome,
            Outcome::Failed {
                reason: FailReason::Auth
            }
        );
        assert_eq!(t.status, Some(401));

        let dead = OpenAiStream::new("http://127.0.0.1:9", "k".into(), SessionClock::start()).unwrap();
        let (_, t) = collect(dead.stream(req(2), CancellationToken::new())).await;
        assert_eq!(
            t.outcome,
            Outcome::Failed {
                reason: FailReason::Network
            }
        );
        assert!(t.headers_ms.is_none());
    }

    #[tokio::test]
    async fn an_empty_stream_is_a_failure_not_a_blank_answer() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "text/event-stream")
                    .set_body_string(sse(&[])),
            )
            .mount(&server)
            .await;
        let c = OpenAiStream::new(&server.uri(), "k".into(), SessionClock::start()).unwrap();
        let (_, t) = collect(c.stream(req(1), CancellationToken::new())).await;
        assert_eq!(
            t.outcome,
            Outcome::Failed {
                reason: FailReason::Empty
            }
        );
    }

    #[tokio::test]
    async fn cancelling_before_the_headers_ends_the_request() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_delay(Duration::from_secs(5))
                    .set_body_string(sse(&["x y."])),
            )
            .mount(&server)
            .await;
        let c = OpenAiStream::new(&server.uri(), "k".into(), SessionClock::start()).unwrap();
        let cancel = CancellationToken::new();
        let rx = c.stream(req(1), cancel.clone());
        tokio::time::sleep(Duration::from_millis(100)).await;
        cancel.cancel();
        let (text, t) = collect(rx).await;
        assert!(text.is_empty());
        assert_eq!(t.outcome, Outcome::Cancelled { streaming: false });
        assert!(t.usage.estimated && t.usage.input_tokens > 0);
        assert!(t.end_ms - t.queued_ms < 2000.0);
    }

    #[tokio::test]
    async fn warm_up_is_the_free_models_call_and_is_throttled() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/models"))
            .respond_with(ResponseTemplate::new(200).set_body_string("{\"data\":[]}"))
            .expect(1)
            .mount(&server)
            .await;
        let c = OpenAiStream::new(&server.uri(), "k".into(), SessionClock::start()).unwrap();
        c.warm();
        c.warm();
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}
