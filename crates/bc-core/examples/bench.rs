//! The offline benchmark (M5): scripted interviews as timed question events,
//! simulated providers with set latency distributions, and the real pipeline
//! in between (engine, matcher, grounding, prompts, answer parser).
//!
//! PLUMBING CHECK — NEVER QUOTED AS SPEED. It shows that every path works,
//! cancels and never shows a stale answer. The latencies it prints are the
//! simulator's, not a provider's.
//!
//! `cargo run -p bc-core --example bench`

use bc_core::answer::engine::{CardUpdate, Engine, EngineConfig, EngineStats, Input, Output, PreparedItem};
use bc_core::answer::matcher::eval::fixture;
use bc_core::answer::prompts::SessionContext;
use bc_core::audio::Source;
use bc_core::clock::SessionClock;
use bc_core::detect::QuestionEvent;
use bc_core::grounding::Grounding;
use bc_core::metrics::{AnswerPath, LatencyRecord};
use bc_core::provider::llm::{Outcome, Purpose, RequestTiming};
use bc_core::provider::sim::{Latency, Rng, SimConfig, SimProvider};
use bc_core::sessions::{Scenario, SessionKind, SetupMode};
use bc_core::settings::Settings;
use bc_core::store::Store;
use std::collections::HashMap;
use std::sync::Arc;

/// Speech: about 2.6 words a second; Nemotron hands text over in 560 ms
/// chunks; detection adds its own delay; VAD declares the end 300 ms after the
/// last word.
const WORDS_PER_S: f64 = 2.6;
const CHUNK_MS: f64 = 560.0;
const DETECT_MS: f64 = 60.0;
const VAD_MS: f64 = 300.0;

#[derive(Clone)]
struct Line {
    text: String,
    /// The engine should treat this as a question.
    question: bool,
    /// Utterance this one corrects.
    corrects: Option<usize>,
    /// Gap before it starts (the candidate answering), ms.
    gap_ms: f64,
}

/// Three scripted interviews from the fixture set: spoken variants of
/// prepared questions, novel questions, one correction, one non-question.
fn interviews() -> Vec<Vec<Line>> {
    let f = fixture();
    let mut rng = Rng(11);
    let q = |t: &str| Line {
        text: t.into(),
        question: true,
        corrects: None,
        gap_ms: 0.0,
    };
    let mut all = Vec::new();
    for k in 0..3 {
        let mut lines = Vec::new();
        for i in 0..8 {
            let idx = (k * 8 + i) % f.spoken.len();
            lines.push(q(&f.spoken[idx].text));
            let n = (k * 8 + i) % f.novel.len();
            lines.push(q(&f.novel[n]));
        }
        // A correction of the 4th line, and a remark that isn't a question.
        lines.insert(
            5,
            Line {
                text: "Sorry, I meant how would you shard it by customer region".into(),
                question: true,
                corrects: Some(4),
                gap_ms: 0.0,
            },
        );
        lines.insert(
            9,
            Line {
                text: "Great, that makes sense, thanks for walking me through it".into(),
                question: false,
                corrects: None,
                gap_ms: 0.0,
            },
        );
        for l in &mut lines {
            l.gap_ms = 8_000.0 + rng.unit() * 14_000.0;
        }
        all.push(lines);
    }
    all
}

/// Timed events for one utterance, starting at `t0`.
fn events(u: u64, l: &Line, t0: f64, corrects: Option<u64>) -> (Vec<(f64, QuestionEvent)>, f64) {
    let words: Vec<&str> = l.text.split_whitespace().collect();
    let n = words.len();
    let speak_ms = n as f64 / WORDS_PER_S * 1000.0;
    let end = t0 + speak_ms;
    let mut out = Vec::new();
    let mut t = t0 + CHUNK_MS;
    let mut last_words = 0;
    while t < end + CHUNK_MS {
        let heard = (((t - t0) / speak_ms) * n as f64).floor().min(n as f64) as usize;
        if heard > last_words && heard < n {
            last_words = heard;
            let text = words[..heard].join(" ");
            let spoken_end = t0 + heard as f64 / WORDS_PER_S * 1000.0;
            out.push((
                t + DETECT_MS,
                QuestionEvent {
                    utterance: u,
                    source: Source::Them,
                    text,
                    is_final: false,
                    is_question: l.question && heard >= 2,
                    // Detection calls intent clear with ~80% of the words.
                    complete: l.question && heard * 5 >= n * 4,
                    confidence: if l.question { 0.8 } else { 0.2 },
                    spoken_start_ms: t0 as i64,
                    spoken_end_ms: spoken_end as i64,
                    emitted_ms: (t + DETECT_MS) as i64,
                    corrects,
                },
            ));
        }
        t += CHUNK_MS;
    }
    let fin_at = end + VAD_MS + DETECT_MS;
    out.push((
        fin_at,
        QuestionEvent {
            utterance: u,
            source: Source::Them,
            text: l.text.clone(),
            is_final: true,
            is_question: l.question,
            complete: l.question,
            confidence: if l.question { 0.95 } else { 0.1 },
            spoken_start_ms: t0 as i64,
            spoken_end_ms: end as i64,
            emitted_ms: fin_at as i64,
            corrects,
        },
    ));
    (out, fin_at)
}

#[derive(Default)]
struct Run {
    records: Vec<LatencyRecord>,
    requests: Vec<RequestTiming>,
    cards: Vec<CardUpdate>,
    stats: EngineStats,
}

async fn run(prepared: bool, sim: SimConfig) -> Run {
    let clock = SessionClock::start();
    let provider = Arc::new(SimProvider::new(sim, clock));
    let store = Store::memory().unwrap();
    let grounding = Arc::new(Grounding::build(&store, 0, &[], "").unwrap());
    let ctx = SessionContext {
        name: "Alex Morgan".into(),
        kind: SessionKind::Interview,
        mode: SetupMode::Quick,
        scenario: Scenario::SoftwareEngineering,
        custom_prompt: String::new(),
        company: "Acme".into(),
        position: "Backend Engineer".into(),
        meeting_title: String::new(),
        profile_summary: String::new(),
        role_requirements: String::new(),
        settings: Settings::default(),
    };
    let (tx, mut rx, handle) = Engine::spawn(
        EngineConfig {
            auto_paint_ms: Some(16.0),
            ..EngineConfig::default()
        },
        ctx,
        grounding,
        provider,
        clock,
    );
    if prepared {
        for (i, q) in fixture().prepared.iter().enumerate() {
            tx.send(Input::Prepared(PreparedItem {
                ord: i as u32,
                question: q.clone(),
                answer: Some(format!(
                    "Prepared answer {i}, first sentence here.\n- A point.\n- Another point."
                )),
                sources: vec![],
            }))
            .await
            .unwrap();
        }
    }
    let collector = tokio::spawn(async move {
        let mut r = Run::default();
        while let Some(o) = rx.recv().await {
            match o {
                Output::Card(c) => r.cards.push(c),
                Output::Request(t) => r.requests.push(t),
                Output::Latency(l) => r.records.push(l),
            }
        }
        r
    });
    let mut t = 2_000.0;
    let mut u: u64 = 1;
    for interview in interviews() {
        let mut ids: Vec<u64> = Vec::new();
        for line in interview {
            let corrects = line.corrects.map(|i| ids[i]);
            let (evs, fin) = events(u, &line, t, corrects);
            for (at, e) in evs {
                tokio::time::sleep_until(clock.at(at)).await;
                tx.send(Input::Event(e)).await.unwrap();
            }
            ids.push(u);
            u += 1;
            t = fin + line.gap_ms;
        }
        t += 60_000.0;
    }
    tokio::time::sleep_until(clock.at(t + 30_000.0)).await;
    tx.send(Input::Stop).await.unwrap();
    let stats = handle.await.unwrap();
    drop(tx);
    let mut r = collector.await.unwrap();
    r.stats = stats;
    r
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * p).round() as usize]
}

/// Stale-answer checks: for each card, revisions only grow, and once a newer
/// revision appears, no update for an older one follows.
fn stale_violations(cards: &[CardUpdate]) -> usize {
    let mut newest: HashMap<u64, u32> = HashMap::new();
    let mut bad = 0;
    for c in cards {
        let n = newest.entry(c.card).or_insert(0);
        if c.rev < *n {
            bad += 1;
        }
        *n = (*n).max(c.rev);
    }
    bad
}

fn report(name: &str, r: &Run) {
    println!("\n### {name}\n");
    let total = r.records.len();
    let mut by: HashMap<AnswerPath, Vec<f64>> = HashMap::new();
    for rec in &r.records {
        if let Some(v) = rec.detail.get("end_to_first_sentence_ms").and_then(|v| v.as_f64()) {
            by.entry(rec.path).or_default().push(v);
        }
    }
    let hits = r
        .records
        .iter()
        .filter(|x| {
            matches!(
                x.path,
                AnswerPath::Prepared | AnswerPath::EarlyMatch | AnswerPath::Speculative
            )
        })
        .count();
    println!(
        "Questions answered: {total} · hit rate (prepared + early match + speculative kept): {}/{} = {:.0}%\n",
        hits,
        total,
        hits as f64 / total.max(1) as f64 * 100.0
    );
    println!("| Path | Answers | end → first sentence p50 (sim) | p95 (sim) |\n| --- | --- | --- | --- |");
    for p in [
        AnswerPath::EarlyMatch,
        AnswerPath::Prepared,
        AnswerPath::Speculative,
        AnswerPath::Fresh,
    ] {
        let mut v = by.get(&p).cloned().unwrap_or_default();
        let n = v.len();
        let (a, b) = (pct(&mut v, 0.5), pct(&mut v, 0.95));
        println!(
            "| {} | {n} | {} | {} |",
            p.as_str(),
            if n > 0 { format!("{a:.0} ms") } else { "—".into() },
            if n > 0 { format!("{b:.0} ms") } else { "—".into() }
        );
    }
    let mut seen: HashMap<i64, Vec<String>> = HashMap::new();
    for rec in &r.records {
        let card = rec.detail.get("card").and_then(|v| v.as_i64()).unwrap_or(-1);
        seen.entry(card).or_default().push(rec.path.as_str().to_string());
    }
    let mut q: Vec<i64> = r
        .records
        .iter()
        .filter_map(|x| x.detail.get("provider_queued_ms").and_then(|v| v.as_f64()))
        .map(|v| (v * 10.0) as i64)
        .collect();
    let n = q.len();
    q.sort();
    q.dedup();
    let done = r
        .requests
        .iter()
        .filter(|t| t.outcome == Outcome::Done && matches!(t.purpose, Purpose::Fresh | Purpose::Speculative))
        .count();
    let distinct = q.len();
    let _ = &seen;
    let s = &r.stats;
    let cancelled: Vec<&RequestTiming> = r
        .requests
        .iter()
        .filter(|t| matches!(t.outcome, Outcome::Cancelled { .. }))
        .collect();
    println!(
        "\nRequests: {} (speculative {}, fresh {}) · speculative kept {} · cancelled {} ({} mid-stream) · failed {}",
        r.requests.len(),
        r.requests.iter().filter(|t| t.purpose == Purpose::Speculative).count(),
        r.requests.iter().filter(|t| t.purpose == Purpose::Fresh).count(),
        s.speculative_kept,
        cancelled.len(),
        cancelled
            .iter()
            .filter(|t| t.outcome == Outcome::Cancelled { streaming: true })
            .count(),
        s.failed
    );
    println!(
        "Speculative tokens: {} in / {} out · cancelled tokens (estimated): {} in / {} out",
        s.speculative_input_tokens, s.speculative_output_tokens, s.cancelled_input_tokens, s.cancelled_output_tokens
    );
    println!(
        "Early matches {} · matched at the end {} · matches replaced by a different final {} · withdrawn {}",
        s.early_matches, s.prepared_matches, s.replaced_matches, s.withdrawn
    );
    let cards: std::collections::HashSet<u64> = r.cards.iter().map(|c| c.card).collect();
    println!(
        "Stale-answer checks: {} late updates for a replaced revision · {} stale deltas dropped by the engine (never shown) · {} cards for {} question utterances (corrections share a card) · {n} request-backed answers from {distinct} distinct requests ({done} completed): every answer has its own request",
        stale_violations(&r.cards),
        s.stale_deltas_dropped,
        cards.len(),
        s.questions
    );
    assert_eq!(n, distinct, "an answer reused another question's request");
    assert_eq!(stale_violations(&r.cards), 0, "a replaced revision was updated");
}

#[tokio::main(flavor = "current_thread", start_paused = true)]
async fn main() {
    println!("# M5 offline benchmark");
    println!();
    println!("**PLUMBING CHECK — NOT A SPEED MEASUREMENT.** Simulated providers, scripted speech, paused time. The latencies below are the simulator's settings flowing through the real pipeline. Never quote them as BrainCue's speed.");
    println!();
    println!(
        "Script: 3 interviews × 18 utterances (spoken variants of prepared questions, novel questions, one correction and one non-question each). Speech {WORDS_PER_S} words/s, text in {CHUNK_MS} ms chunks, detection +{DETECT_MS} ms, VAD end +{VAD_MS} ms. Paint reported 16 ms after the first sentence is ready."
    );
    let slow = SimConfig::default();
    let fast = SimConfig {
        first_token: Latency {
            median_ms: 450.0,
            spread: 1.5,
        },
        ..SimConfig::default()
    };
    println!(
        "\nSimulated provider A: first token p50 {:.0} ms (p95 ×{}), {} tokens/s, cold connect {:.0} ms. Provider B: first token p50 {:.0} ms.",
        slow.first_token.median_ms, slow.first_token.spread, slow.tokens_per_s, slow.cold_connect.median_ms, fast.first_token.median_ms
    );
    report("Provider A, with a prepared set", &run(true, slow.clone()).await);
    report(
        "Provider A, no prepared set (speculative and fresh only)",
        &run(false, slow).await,
    );
    report("Provider B, with a prepared set", &run(true, fast).await);
    println!("\n**PLUMBING CHECK — NOT A SPEED MEASUREMENT.**");
}
