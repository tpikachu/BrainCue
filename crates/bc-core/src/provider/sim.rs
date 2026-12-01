//! A simulated model provider for tests and the offline benchmark: set
//! latency distributions, a seeded random source, and answers that follow the
//! prompt's format (first line, then points with citations). Nothing leaves
//! the machine and nothing is paid for.
//!
//! Timings come from tokio's clock, so under paused time a simulated second
//! takes no wall time and runs are repeatable.

use super::llm::{
    estimate_tokens, first_sentence_end, Connection, LlmEvent, LlmProvider, LlmRequest, Outcome, RequestTiming, Usage,
};
use crate::clock::SessionClock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// A latency in ms: a median and a spread (log-normal-ish), clamped.
#[derive(Clone, Copy, Debug)]
pub struct Latency {
    pub median_ms: f64,
    /// p95 / median.
    pub spread: f64,
}

impl Latency {
    pub const fn fixed(ms: f64) -> Latency {
        Latency {
            median_ms: ms,
            spread: 1.0,
        }
    }
    fn sample(&self, rng: &mut Rng) -> f64 {
        if self.spread <= 1.0 {
            return self.median_ms;
        }
        // z ~ N(0,1) via Box–Muller; p95 at z = 1.645.
        let (u1, u2) = (rng.unit().max(1e-9), rng.unit());
        let z = (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos();
        let sigma = self.spread.ln() / 1.645;
        (self.median_ms * (sigma * z).exp()).clamp(self.median_ms / 4.0, self.median_ms * self.spread * 3.0)
    }
}

/// The simulated provider's behaviour.
#[derive(Clone, Debug)]
pub struct SimConfig {
    /// Request → first token (includes connection, queueing, model start).
    pub first_token: Latency,
    /// Output speed after the first token.
    pub tokens_per_s: f64,
    /// Extra time for a request on a cold connection.
    pub cold_connect: Latency,
    /// How long a connection stays warm without traffic.
    pub keep_warm: Duration,
    /// Fail this fraction of requests (0.0–1.0) with a network error.
    pub fail_rate: f64,
    pub seed: u64,
}

impl Default for SimConfig {
    /// Roughly 2.x's measured provider: first token p50 ~1.9 s, p95 ~3 s.
    fn default() -> Self {
        SimConfig {
            first_token: Latency {
                median_ms: 1900.0,
                spread: 1.6,
            },
            tokens_per_s: 60.0,
            cold_connect: Latency {
                median_ms: 180.0,
                spread: 1.5,
            },
            keep_warm: Duration::from_secs(30),
            fail_rate: 0.0,
            seed: 7,
        }
    }
}

/// Counters the benchmark and tests read.
#[derive(Debug, Default)]
pub struct SimStats {
    pub requests: AtomicU64,
    pub cancelled: AtomicU64,
    pub warmups: AtomicU64,
}

pub struct SimProvider {
    cfg: SimConfig,
    clock: SessionClock,
    rng: Mutex<Rng>,
    last_traffic: Mutex<Option<tokio::time::Instant>>,
    pub stats: Arc<SimStats>,
    /// question text → answer text overrides (tests).
    answers: Mutex<Vec<(String, String)>>,
}

impl SimProvider {
    pub fn new(cfg: SimConfig, clock: SessionClock) -> SimProvider {
        SimProvider {
            rng: Mutex::new(Rng(cfg.seed.max(1))),
            cfg,
            clock,
            last_traffic: Mutex::new(None),
            stats: Arc::default(),
            answers: Mutex::new(Vec::new()),
        }
    }

    /// Make questions containing `needle` get exactly `answer`.
    pub fn answer_for(&self, needle: &str, answer: &str) {
        self.answers
            .lock()
            .unwrap()
            .push((needle.to_lowercase(), answer.to_string()));
    }

    fn answer_text(&self, req: &LlmRequest) -> String {
        let q = question_of(&req.user);
        if let Some((_, a)) = self
            .answers
            .lock()
            .unwrap()
            .iter()
            .find(|(n, _)| q.to_lowercase().contains(n))
        {
            return a.clone();
        }
        if req.purpose == super::llm::Purpose::PrepareQuestions {
            return (1..=30)
                .map(|i| format!("Simulated likely question number {i}?"))
                .collect::<Vec<_>>()
                .join("\n");
        }
        let topic: String = q.split_whitespace().take(6).collect::<Vec<_>>().join(" ");
        let cite = if req.user.contains("[1] (") { " [1]" } else { "" };
        format!(
            "Here is my short answer about {topic}.\n- The first point, said simply{cite}.\n- A second point with one concrete detail.\n- A closing point on the result."
        )
    }

    fn connection(&self) -> (Connection, f64) {
        let now = tokio::time::Instant::now();
        let mut last = self.last_traffic.lock().unwrap();
        let warm = last.is_some_and(|l| now.duration_since(l) < self.cfg.keep_warm);
        *last = Some(now);
        if warm {
            (Connection::Reused, 0.0)
        } else {
            let ms = self.cfg.cold_connect.sample(&mut self.rng.lock().unwrap());
            (Connection::New { connect_ms: ms }, ms)
        }
    }
}

/// The QUESTION section of a user prompt (or the whole text).
fn question_of(user: &str) -> String {
    match user.split_once("\nQUESTION\n") {
        Some((_, rest)) => rest.split("\n\n").next().unwrap_or(rest).to_string(),
        None => user.to_string(),
    }
}

impl LlmProvider for SimProvider {
    fn stream(&self, req: LlmRequest, cancel: CancellationToken) -> mpsc::Receiver<LlmEvent> {
        let (tx, rx) = mpsc::channel(64);
        self.stats.requests.fetch_add(1, Ordering::Relaxed);
        let (connection, connect_ms) = self.connection();
        let (first, fail) = {
            let mut rng = self.rng.lock().unwrap();
            (self.cfg.first_token.sample(&mut rng), rng.unit() < self.cfg.fail_rate)
        };
        let text = self.answer_text(&req);
        let per_token = Duration::from_secs_f64(1.0 / self.cfg.tokens_per_s.max(1.0));
        let clock = self.clock;
        let stats = self.stats.clone();
        let input = estimate_tokens(&req.system) + estimate_tokens(&req.user);
        tokio::spawn(async move {
            let mut t = RequestTiming::new(&req, &clock);
            t.connection = connection;
            let headers_after = Duration::from_secs_f64((connect_ms + first * 0.6) / 1000.0);
            let first_after = Duration::from_secs_f64((connect_ms + first) / 1000.0);
            let start = tokio::time::Instant::now();
            let cancelled = |t: &mut RequestTiming, streaming: bool, out: &str| {
                t.outcome = Outcome::Cancelled { streaming };
                t.usage = Usage {
                    input_tokens: input,
                    cached_input_tokens: 0,
                    output_tokens: estimate_tokens(out),
                    estimated: true,
                };
                t.end_ms = clock.now_ms();
            };
            tokio::select! {
                _ = cancel.cancelled() => {
                    stats.cancelled.fetch_add(1, Ordering::Relaxed);
                    cancelled(&mut t, false, "");
                    let _ = tx.send(LlmEvent::End(t)).await;
                    return;
                }
                _ = tokio::time::sleep_until(start + headers_after) => {}
            }
            t.headers_ms = Some(clock.now_ms());
            t.status = Some(if fail { 503 } else { 200 });
            if fail {
                t.outcome = Outcome::Failed {
                    reason: super::llm::FailReason::Network,
                };
                t.end_ms = clock.now_ms();
                let _ = tx.send(LlmEvent::End(t)).await;
                return;
            }
            tokio::select! {
                _ = cancel.cancelled() => {
                    stats.cancelled.fetch_add(1, Ordering::Relaxed);
                    cancelled(&mut t, false, "");
                    let _ = tx.send(LlmEvent::End(t)).await;
                    return;
                }
                _ = tokio::time::sleep_until(start + first_after) => {}
            }
            t.first_event_ms = Some(clock.now_ms());
            // Stream word by word (a word ~ 1.3 tokens).
            let mut sent = String::new();
            let words: Vec<String> = split_keep(&text);
            for (i, w) in words.iter().enumerate() {
                if i > 0 {
                    let wait = per_token.mul_f64(1.3);
                    tokio::select! {
                        _ = cancel.cancelled() => {
                            stats.cancelled.fetch_add(1, Ordering::Relaxed);
                            cancelled(&mut t, true, &sent);
                            let _ = tx.send(LlmEvent::End(t)).await;
                            return;
                        }
                        _ = tokio::time::sleep(wait) => {}
                    }
                }
                let now = clock.now_ms();
                t.first_token_ms.get_or_insert(now);
                sent.push_str(w);
                if t.first_sentence_ms.is_none() && first_sentence_end(&sent).is_some() {
                    t.first_sentence_ms = Some(now);
                }
                if tx.send(LlmEvent::Delta(w.clone())).await.is_err() {
                    stats.cancelled.fetch_add(1, Ordering::Relaxed);
                    cancelled(&mut t, true, &sent);
                    return;
                }
            }
            t.first_sentence_ms.get_or_insert(clock.now_ms());
            t.usage = Usage {
                input_tokens: input,
                cached_input_tokens: 0,
                output_tokens: estimate_tokens(&sent),
                estimated: true,
            };
            t.end_ms = clock.now_ms();
            let _ = tx.send(LlmEvent::End(t)).await;
        });
        rx
    }

    fn warm(&self) {
        self.stats.warmups.fetch_add(1, Ordering::Relaxed);
        // A warm-up opens the connection like real traffic would.
        let _ = self.connection();
    }
}

/// Split into words keeping their trailing whitespace, so joined deltas equal
/// the text.
fn split_keep(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_space = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            in_space = true;
            cur.push(ch);
        } else {
            if in_space && !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            in_space = false;
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// xorshift64*: small, seeded, good enough for simulated latencies.
#[derive(Debug)]
pub struct Rng(pub u64);

impl Rng {
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::super::llm::Purpose;
    use super::*;

    fn req(user: &str) -> LlmRequest {
        LlmRequest {
            id: 1,
            purpose: Purpose::Fresh,
            model: "sim".into(),
            system: "s".into(),
            user: user.into(),
            max_output_tokens: 200,
        }
    }

    #[tokio::test(start_paused = true)]
    async fn streams_on_simulated_time_and_cancels() {
        let clock = SessionClock::start();
        let p = SimProvider::new(
            SimConfig {
                first_token: Latency::fixed(1000.0),
                cold_connect: Latency::fixed(100.0),
                ..SimConfig::default()
            },
            clock,
        );
        let mut rx = p.stream(
            req("SOURCES\n[1] (résumé) x\n\nQUESTION\nWhy Acme?\n\nAnswer"),
            CancellationToken::new(),
        );
        let mut text = String::new();
        let t = loop {
            match rx.recv().await.unwrap() {
                LlmEvent::Delta(d) => text.push_str(&d),
                LlmEvent::End(t) => break t,
            }
        };
        assert!(text.starts_with("Here is my short answer about Why Acme?."));
        assert!(text.contains("[1]"));
        assert_eq!(t.outcome, Outcome::Done);
        assert!(
            (t.first_token_ms.unwrap() - 1100.0).abs() < 1.0,
            "{:?}",
            t.first_token_ms
        );
        assert!(matches!(t.connection, Connection::New { .. }));

        // A second request soon after reuses the connection; cancel it mid-stream.
        let cancel = CancellationToken::new();
        let mut rx = p.stream(req("QUESTION\nWhat next?"), cancel.clone());
        let mut got = 0;
        let t = loop {
            match rx.recv().await.unwrap() {
                LlmEvent::Delta(_) => {
                    got += 1;
                    if got == 3 {
                        cancel.cancel();
                    }
                }
                LlmEvent::End(t) => break t,
            }
        };
        assert_eq!(t.connection, Connection::Reused);
        assert_eq!(t.outcome, Outcome::Cancelled { streaming: true });
        assert!(got <= 4, "deltas after cancel: {got}");
        assert_eq!(p.stats.cancelled.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn the_rng_is_repeatable_and_spreads() {
        let mut a = Rng(7);
        let mut b = Rng(7);
        assert_eq!(a.next_u64(), b.next_u64());
        let l = Latency {
            median_ms: 1000.0,
            spread: 2.0,
        };
        let mut r = Rng(3);
        let mut v: Vec<f64> = (0..2000).map(|_| l.sample(&mut r)).collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let p50 = v[1000];
        let p95 = v[1900];
        assert!((p50 - 1000.0).abs() < 100.0, "{p50}");
        assert!((p95 / p50 - 2.0).abs() < 0.35, "{}", p95 / p50);
    }
}
