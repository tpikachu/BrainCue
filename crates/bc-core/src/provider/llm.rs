//! What the answer engine asks of a model provider, and the timing record of
//! every request — failures and cancellations included, and never any text.
//!
//! Two implementations: [`super::stream::OpenAiStream`] (the Responses API over
//! a pooled HTTP/2 connection) and [`super::sim::SimProvider`] (set latency
//! distributions, for tests and the offline benchmark).

use crate::clock::SessionClock;
use serde::Serialize;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// Why a request was made (kept in its timing record).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    /// A fresh answer, after the question ended.
    Fresh,
    /// Started before the question ended (detection said it's complete).
    Speculative,
    /// The prepared-questions list.
    PrepareQuestions,
    /// One prepared answer.
    PrepareAnswer,
    /// A connection warm-up (no content).
    Warmup,
}

#[derive(Clone, Debug)]
pub struct LlmRequest {
    pub id: u64,
    pub purpose: Purpose,
    pub model: String,
    pub system: String,
    pub user: String,
    pub max_output_tokens: u32,
}

/// How a request ended.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Outcome {
    Done,
    /// Cancelled by the engine; `streaming` says whether text had started.
    Cancelled {
        streaming: bool,
    },
    Failed {
        reason: FailReason,
    },
}

/// Codes only, never the provider's message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FailReason {
    /// 401/403: the key.
    Auth,
    /// 429: rate limit or quota.
    RateLimit,
    /// 404 or a model error.
    Model,
    /// Any other HTTP status.
    Http,
    /// Connect, DNS, TLS, reset.
    Network,
    Timeout,
    /// The stream ended without any text.
    Empty,
    /// The stream couldn't be read.
    Parse,
    /// No key stored.
    NoKey,
}

/// The connection a request went out on.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Connection {
    /// A pooled connection was reused (no new connect during the request).
    Reused,
    /// A new connection was opened: TCP + TLS took `connect_ms`.
    New { connect_ms: f64 },
    /// Not known (simulated providers report what they simulate).
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Usage {
    pub input_tokens: u32,
    pub cached_input_tokens: u32,
    pub output_tokens: u32,
    /// True when the counts are estimates (a cancelled stream reports none).
    pub estimated: bool,
}

/// One request's timing, on the session clock (ms). No text by construction.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RequestTiming {
    pub request_id: u64,
    pub purpose: Purpose,
    pub model: String,
    /// Handed to the client.
    pub queued_ms: f64,
    pub connection: Connection,
    /// Response headers arrived.
    pub headers_ms: Option<f64>,
    pub status: Option<u16>,
    /// `openai-processing-ms`: REPORTED by the provider, not observed.
    pub provider_reported_ms: Option<u32>,
    /// The first stream event of any kind.
    pub first_event_ms: Option<f64>,
    /// The first text delta.
    pub first_token_ms: Option<f64>,
    /// The first complete sentence (or first line) had arrived.
    pub first_sentence_ms: Option<f64>,
    pub end_ms: f64,
    pub outcome: Outcome,
    pub usage: Usage,
    pub service_tier: Option<String>,
}

impl RequestTiming {
    pub fn new(req: &LlmRequest, clock: &SessionClock) -> RequestTiming {
        let now = clock.now_ms();
        RequestTiming {
            request_id: req.id,
            purpose: req.purpose,
            model: req.model.clone(),
            queued_ms: now,
            connection: Connection::Unknown,
            headers_ms: None,
            status: None,
            provider_reported_ms: None,
            first_event_ms: None,
            first_token_ms: None,
            first_sentence_ms: None,
            end_ms: now,
            outcome: Outcome::Done,
            usage: Usage::default(),
            service_tier: None,
        }
    }

    /// Request → first token, if there was one.
    pub fn to_first_token(&self) -> Option<f64> {
        self.first_token_ms.map(|t| t - self.queued_ms)
    }

    /// Numbers only, for the latency record's detail column.
    pub fn numbers(&self, prefix: &str) -> serde_json::Map<String, serde_json::Value> {
        let mut m = serde_json::Map::new();
        let mut put = |k: &str, v: Option<f64>| {
            if let Some(v) = v {
                m.insert(format!("{prefix}{k}"), serde_json::json!((v * 10.0).round() / 10.0));
            }
        };
        put("queued_ms", Some(self.queued_ms));
        put("headers_ms", self.headers_ms);
        put("first_event_ms", self.first_event_ms);
        put("first_token_ms", self.first_token_ms);
        put("first_sentence_ms", self.first_sentence_ms);
        put("end_ms", Some(self.end_ms));
        put("status", self.status.map(f64::from));
        put("provider_reported_ms", self.provider_reported_ms.map(f64::from));
        if let Connection::New { connect_ms } = self.connection {
            put("connect_ms", Some(connect_ms));
        }
        put(
            "connection_reused",
            Some(if self.connection == Connection::Reused {
                1.0
            } else {
                0.0
            }),
        );
        put("input_tokens", Some(self.usage.input_tokens as f64));
        put("cached_input_tokens", Some(self.usage.cached_input_tokens as f64));
        put("output_tokens", Some(self.usage.output_tokens as f64));
        m
    }
}

/// What a stream sends, in order: text deltas, then exactly one `End`.
#[derive(Clone, Debug)]
pub enum LlmEvent {
    Delta(String),
    End(RequestTiming),
}

/// A model provider the engine can stream answers from.
pub trait LlmProvider: Send + Sync {
    /// Start a request. Text arrives as `Delta`s; exactly one `End` follows,
    /// also on failure or cancellation. Cancelling `cancel` stops the request
    /// (a cancelled stream sends no more deltas).
    fn stream(&self, req: LlmRequest, cancel: CancellationToken) -> mpsc::Receiver<LlmEvent>;

    /// Open (or keep open) a connection without sending content: called when
    /// the other side starts speaking. Free and throttled by the provider.
    fn warm(&self) {}
}

/// Where the first sentence ends in `text`, if it has: a sentence end
/// (". ", "? ", "! " or a line break) after at least two words.
pub fn first_sentence_end(text: &str) -> Option<usize> {
    let mut words = 0;
    let mut prev_space = true;
    let b = text.as_bytes();
    for (i, ch) in text.char_indices() {
        if ch.is_whitespace() {
            prev_space = true;
            if ch == '\n' && words >= 2 {
                return Some(i);
            }
        } else {
            if prev_space {
                words += 1;
            }
            prev_space = false;
            if matches!(ch, '.' | '?' | '!' | '。' | '？' | '！') && words >= 2 {
                let next = b.get(i + ch.len_utf8()).copied();
                if next.is_none_or(|n| n == b' ' || n == b'\n') {
                    // A full stop at the very end counts only once more text
                    // (or the end of the stream) confirms it; callers check.
                    if next.is_some() {
                        return Some(i + ch.len_utf8());
                    }
                }
            }
        }
    }
    None
}

/// A rough token estimate for text that has no usage numbers (cancelled
/// streams): about four characters a token.
pub fn estimate_tokens(text: &str) -> u32 {
    (text.chars().count() as u32).div_ceil(4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_sentence_detection() {
        assert_eq!(first_sentence_end("I led the migration. Then"), Some(20));
        assert_eq!(first_sentence_end("I led the migration."), None, "not confirmed yet");
        assert_eq!(first_sentence_end("Yes. No"), None, "one word isn't a sentence");
        assert_eq!(first_sentence_end("I would start\n- with"), Some(13));
        assert_eq!(
            first_sentence_end("We used v2.3 here and"),
            None,
            "a dot inside a token"
        );
        assert_eq!(estimate_tokens("abcdefgh"), 2);
    }

    #[test]
    fn timing_numbers_carry_no_text() {
        let clock = SessionClock::start();
        let req = LlmRequest {
            id: 1,
            purpose: Purpose::Fresh,
            model: "gpt-6-luna".into(),
            system: "secret system".into(),
            user: "tell me about yourself".into(),
            max_output_tokens: 100,
        };
        let mut t = RequestTiming::new(&req, &clock);
        t.first_token_ms = Some(t.queued_ms + 812.0);
        t.connection = Connection::New { connect_ms: 95.0 };
        let n = t.numbers("p_");
        assert!(n.values().all(|v| v.is_number()));
        assert!(n.contains_key("p_connect_ms") && n.contains_key("p_first_token_ms"));
        let all = serde_json::to_string(&t).unwrap();
        assert!(!all.contains("tell me") && !all.contains("secret"));
    }
}
