//! Prepared answers (PLAN §4, layer 1): the ~30 likeliest questions and their
//! answers, generated in the background from the scenario, the selected
//! documents and the job description.
//!
//! **Never pay twice for the same inputs.** A set is keyed by everything that
//! changes its answers:
//! - the profile and session kind;
//! - the scenario, or the Custom prompt;
//! - the company, position and job description;
//! - the selected documents' text hashes;
//! - the answer model, length, structure and language;
//! - the prompt version.
//!
//! An unchanged sheet finds its set and reuses it, finished or not. A
//! half-done set resumes where it stopped.
//!
//! **Generation:**
//! 1. One request for the questions list.
//! 2. One request per answer, a few at a time, with the same system prompt
//!    and user prompt as a live answer. A prepared answer reads like a fresh
//!    one, and the cached prefix serves every one of them.
//!
//! It stops at the token cap per set, or when cancelled (the sheet was left
//! without starting).

use super::engine::PreparedItem;
use super::format::parse;
use super::prompts::{
    prepared_answer_prompt, prepared_questions_max_tokens, prepared_questions_prompt, SessionContext, PROMPT_VERSION,
};
use crate::grounding::{Grounding, SourceRef};
use crate::provider::llm::{LlmEvent, LlmProvider, LlmRequest, Outcome, Purpose, RequestTiming};
use crate::sessions::{SessionKind, SessionSetup};
use crate::store::Store;
use crate::{CoreError, Result};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::sync::Arc;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

/// How many questions a set prepares.
pub const SET_SIZE: usize = 30;
/// Answers generated at once.
pub const PARALLEL: usize = 4;
/// The token cap per set (input + output, cached input counted in full).
/// About twice what a full set uses (results/M5.md), so it only stops a
/// runaway.
pub const TOKEN_CAP: u64 = 120_000;

/// The key of a prepared set: a hash of every input that changes it.
pub fn set_key(profile_id: i64, setup: &SessionSetup, doc_hashes: &[String], ctx: &SessionContext) -> String {
    let mut h = Sha256::new();
    let mut put = |k: &str, v: &str| {
        h.update(k.as_bytes());
        h.update([0]);
        h.update(v.as_bytes());
        h.update([0]);
    };
    put("v", &PROMPT_VERSION.to_string());
    put("profile", &profile_id.to_string());
    put("setup", &serde_json::to_string(setup).unwrap_or_default());
    let mut docs = doc_hashes.to_vec();
    docs.sort();
    put("docs", &docs.join(","));
    put("name", &ctx.name);
    put("model", &ctx.settings.answer_model);
    put("length", &format!("{:?}", ctx.settings.response_length));
    put("structure", &format!("{:?}", ctx.settings.answer_structure));
    put("language", &ctx.settings.language);
    let d = h.finalize();
    d.iter().take(16).map(|b| format!("{b:02x}")).collect()
}

/// A set's progress, as the setup sheet shows it ("18 of 30 ready").
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub struct PrepareProgress {
    pub key: String,
    pub ready: u32,
    pub planned: u32,
    pub status: SetStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub enum SetStatus {
    Generating,
    Ready,
    /// Stopped at the token cap, or some answers failed.
    Partial,
    /// Left without starting (resumes if the same sheet comes back).
    Stopped,
    Failed,
    /// No key stored: nothing generated.
    NoKey,
}

impl SetStatus {
    fn as_str(self) -> &'static str {
        match self {
            SetStatus::Generating => "generating",
            SetStatus::Ready => "ready",
            SetStatus::Partial => "partial",
            SetStatus::Stopped => "stopped",
            SetStatus::Failed => "failed",
            SetStatus::NoKey => "no_key",
        }
    }
    fn parse(s: &str) -> SetStatus {
        match s {
            "ready" => SetStatus::Ready,
            "partial" => SetStatus::Partial,
            "stopped" => SetStatus::Stopped,
            "failed" => SetStatus::Failed,
            "no_key" => SetStatus::NoKey,
            _ => SetStatus::Generating,
        }
    }
}

/// Token use of a set, for the cost report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct SetUsage {
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
}

impl SetUsage {
    pub fn total(&self) -> u64 {
        self.input_tokens + self.output_tokens
    }
    fn add(&mut self, t: &RequestTiming) {
        self.input_tokens += t.usage.input_tokens as u64;
        self.cached_input_tokens += t.usage.cached_input_tokens as u64;
        self.output_tokens += t.usage.output_tokens as u64;
    }
}

// ---- the store ---------------------------------------------------------------------

pub mod store {
    use super::*;

    pub fn create_or_get(store: &Store, key: &str, profile_id: i64, planned: u32) -> Result<PrepareProgress> {
        store.conn().execute(
            "INSERT INTO prepared_sets (key, profile_id, status, planned) VALUES (?1, ?2, 'generating', ?3)
             ON CONFLICT(key) DO NOTHING",
            params![key, profile_id, planned],
        )?;
        progress(store, key)
    }

    pub fn progress(store: &Store, key: &str) -> Result<PrepareProgress> {
        let (status, planned): (String, u32) = store
            .conn()
            .query_row(
                "SELECT status, planned FROM prepared_sets WHERE key = ?1",
                params![key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or(CoreError::NotFound("prepared set"))?;
        let ready: u32 = store.conn().query_row(
            "SELECT COUNT(*) FROM prepared_items WHERE set_key = ?1 AND answer IS NOT NULL",
            params![key],
            |r| r.get(0),
        )?;
        Ok(PrepareProgress {
            key: key.to_string(),
            ready,
            planned,
            status: SetStatus::parse(&status),
        })
    }

    pub fn set_status(store: &Store, key: &str, status: SetStatus) -> Result<()> {
        store.conn().execute(
            "UPDATE prepared_sets SET status = ?1, updated_at = unixepoch() WHERE key = ?2",
            params![status.as_str(), key],
        )?;
        Ok(())
    }

    pub fn add_usage(store: &Store, key: &str, u: &SetUsage) -> Result<()> {
        store.conn().execute(
            "UPDATE prepared_sets SET input_tokens = input_tokens + ?1, cached_input_tokens = cached_input_tokens + ?2,
             output_tokens = output_tokens + ?3 WHERE key = ?4",
            params![
                u.input_tokens as i64,
                u.cached_input_tokens as i64,
                u.output_tokens as i64,
                key
            ],
        )?;
        Ok(())
    }

    pub fn usage(store: &Store, key: &str) -> Result<SetUsage> {
        Ok(store.conn().query_row(
            "SELECT input_tokens, cached_input_tokens, output_tokens FROM prepared_sets WHERE key = ?1",
            params![key],
            |r| {
                Ok(SetUsage {
                    input_tokens: r.get::<_, i64>(0)? as u64,
                    cached_input_tokens: r.get::<_, i64>(1)? as u64,
                    output_tokens: r.get::<_, i64>(2)? as u64,
                })
            },
        )?)
    }

    pub fn save_questions(store: &Store, key: &str, questions: &[String]) -> Result<()> {
        for (i, q) in questions.iter().enumerate() {
            store.conn().execute(
                "INSERT INTO prepared_items (set_key, ord, question) VALUES (?1, ?2, ?3)
                 ON CONFLICT(set_key, ord) DO NOTHING",
                params![key, i as u32, q],
            )?;
        }
        store.conn().execute(
            "UPDATE prepared_sets SET planned = ?1 WHERE key = ?2",
            params![questions.len() as u32, key],
        )?;
        Ok(())
    }

    pub fn save_answer(store: &Store, key: &str, item: &PreparedItem) -> Result<()> {
        store.conn().execute(
            "UPDATE prepared_items SET answer = ?1, sources_json = ?2 WHERE set_key = ?3 AND ord = ?4",
            params![
                item.answer,
                serde_json::to_string(&item.sources).unwrap_or_else(|_| "[]".into()),
                key,
                item.ord
            ],
        )?;
        Ok(())
    }

    pub fn items(store: &Store, key: &str) -> Result<Vec<PreparedItem>> {
        let mut st = store.conn().prepare(
            "SELECT ord, question, answer, sources_json FROM prepared_items WHERE set_key = ?1 ORDER BY ord",
        )?;
        let v = st
            .query_map(params![key], |r| {
                let sources: String = r.get(3)?;
                Ok(PreparedItem {
                    ord: r.get(0)?,
                    question: r.get(1)?,
                    answer: r.get(2)?,
                    sources: serde_json::from_str::<Vec<SourceRef>>(&sources).unwrap_or_default(),
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(v)
    }

    /// Prepared answers are stored with the session: its set.
    pub fn link_session(store: &Store, session_id: i64, key: &str) -> Result<()> {
        store.conn().execute(
            "UPDATE sessions SET prepared_key = ?1 WHERE id = ?2",
            params![key, session_id],
        )?;
        Ok(())
    }
}

// ---- generation ---------------------------------------------------------------------

/// What the generator reports, in order. The caller stores them and feeds
/// ready items to the engine.
#[derive(Clone, Debug)]
pub enum PrepareEvent {
    Questions(Vec<String>),
    Item(PreparedItem),
    Request(RequestTiming),
    Done { status: SetStatus, usage: SetUsage },
}

/// One line per question: numbering, bullets and quotes stripped; blank,
/// duplicate and non-question lines dropped.
pub fn parse_questions(text: &str, max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let mut l = line.trim().trim_start_matches(['-', '*', '•']).trim();
        if let Some(pos) = l.find(['.', ')']) {
            if pos <= 3 && l[..pos].chars().all(|c| c.is_ascii_digit()) {
                l = l[pos + 1..].trim();
            }
        }
        let l = l.trim_matches('"').trim();
        if l.split_whitespace().count() < 3 {
            continue;
        }
        let low = l.to_lowercase();
        if out.iter().any(|q| q.to_lowercase() == low) {
            continue;
        }
        out.push(l.to_string());
        if out.len() == max {
            break;
        }
    }
    out
}

async fn run_request(
    provider: &dyn LlmProvider,
    req: LlmRequest,
    cancel: CancellationToken,
) -> (String, RequestTiming) {
    let mut rx = provider.stream(req, cancel);
    let mut text = String::new();
    while let Some(ev) = rx.recv().await {
        match ev {
            LlmEvent::Delta(d) => text.push_str(&d),
            LlmEvent::End(t) => return (text, t),
        }
    }
    unreachable!("a provider stream always ends with End")
}

/// Generate (or resume) a set. `existing` holds what's already stored: its
/// questions are reused, and answered items are skipped.
pub async fn generate(
    provider: Arc<dyn LlmProvider>,
    ctx: SessionContext,
    grounding: Arc<Grounding>,
    existing: Vec<PreparedItem>,
    cap: u64,
    cancel: CancellationToken,
    out: mpsc::Sender<PrepareEvent>,
) -> SetUsage {
    let system = ctx.system_prompt();
    let mut usage = SetUsage::default();
    let mut next_id: u64 = 1_000_000;
    let mut id = || {
        next_id += 1;
        next_id
    };
    // 1. The questions (reused when the set already has them).
    let questions: Vec<String> = if existing.is_empty() {
        let bg = [
            grounding.summary_source.as_ref(),
            grounding.requirements_source.as_ref(),
        ]
        .into_iter()
        .flatten()
        .map(|p| p.prompt_source())
        .collect::<Vec<_>>();
        let (sys, user) = prepared_questions_prompt(&ctx, SET_SIZE, &bg);
        let req = LlmRequest {
            id: id(),
            purpose: Purpose::PrepareQuestions,
            model: ctx.settings.answer_model.clone(),
            system: sys,
            user,
            max_output_tokens: prepared_questions_max_tokens(SET_SIZE),
        };
        let (text, t) = run_request(provider.as_ref(), req, cancel.clone()).await;
        usage.add(&t);
        let outcome = t.outcome.clone();
        let _ = out.send(PrepareEvent::Request(t)).await;
        match outcome {
            Outcome::Done => {}
            Outcome::Cancelled { .. } => {
                let _ = out
                    .send(PrepareEvent::Done {
                        status: SetStatus::Stopped,
                        usage,
                    })
                    .await;
                return usage;
            }
            Outcome::Failed { .. } => {
                let _ = out
                    .send(PrepareEvent::Done {
                        status: SetStatus::Failed,
                        usage,
                    })
                    .await;
                return usage;
            }
        }
        let qs = parse_questions(&text, SET_SIZE);
        let _ = out.send(PrepareEvent::Questions(qs.clone())).await;
        qs
    } else {
        existing.iter().map(|i| i.question.clone()).collect()
    };
    // 2. The answers, PARALLEL at a time, until done, cancelled or capped.
    let todo: Vec<u32> = (0..questions.len() as u32)
        .filter(|o| !existing.iter().any(|i| i.ord == *o && i.answer.is_some()))
        .collect();
    let mut failed = 0;
    let mut capped = false;
    let mut joins = tokio::task::JoinSet::new();
    let mut queue = todo.into_iter();
    loop {
        while joins.len() < PARALLEL && !cancel.is_cancelled() && !capped {
            let Some(ord) = queue.next() else { break };
            let q = questions[ord as usize].clone();
            let given = grounding.for_question(&q);
            let req = LlmRequest {
                id: id(),
                purpose: Purpose::PrepareAnswer,
                model: ctx.settings.answer_model.clone(),
                system: system.clone(),
                user: prepared_answer_prompt(&q, &given.iter().map(|p| p.prompt_source()).collect::<Vec<_>>()),
                max_output_tokens: ctx.max_output_tokens(),
            };
            let (p, c) = (provider.clone(), cancel.clone());
            joins.spawn(async move {
                let (text, t) = run_request(p.as_ref(), req, c).await;
                (ord, q, given, text, t)
            });
        }
        let Some(done) = joins.join_next().await else { break };
        let Ok((ord, q, given, text, t)) = done else {
            failed += 1;
            continue;
        };
        usage.add(&t);
        let ok = t.outcome == Outcome::Done;
        let _ = out.send(PrepareEvent::Request(t)).await;
        if ok {
            let view = parse(&text, true);
            let sources = grounding.cited(&given, &view.marks);
            let _ = out
                .send(PrepareEvent::Item(PreparedItem {
                    ord,
                    question: q,
                    answer: Some(text),
                    sources,
                }))
                .await;
        } else if !cancel.is_cancelled() {
            failed += 1;
        }
        if usage.total() >= cap {
            capped = true;
        }
    }
    let status = if cancel.is_cancelled() {
        SetStatus::Stopped
    } else if capped || failed > 0 {
        SetStatus::Partial
    } else {
        SetStatus::Ready
    };
    let _ = out.send(PrepareEvent::Done { status, usage }).await;
    usage
}

/// Whether prepared answers apply to a session kind (assessments answer from
/// screenshots, M6).
pub fn applies(kind: SessionKind) -> bool {
    matches!(
        kind,
        SessionKind::Interview | SessionKind::Coding | SessionKind::Meeting
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::sim::{Latency, SimConfig, SimProvider};
    use crate::sessions::{Scenario, SetupMode};
    use crate::settings::Settings;

    fn ctx() -> SessionContext {
        SessionContext {
            name: "Alex".into(),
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
        }
    }

    fn setup(jd: &str) -> SessionSetup {
        SessionSetup::Interview {
            mode: SetupMode::Quick,
            scenario: Scenario::SoftwareEngineering,
            custom_prompt: String::new(),
            company: "Acme".into(),
            position: "Backend Engineer".into(),
            job_description: jd.into(),
            documents: vec![1, 2],
        }
    }

    #[test]
    fn the_key_changes_with_every_input_and_only_then() {
        let c = ctx();
        let k = set_key(1, &setup("Go"), &["a".into(), "b".into()], &c);
        assert_eq!(
            k,
            set_key(1, &setup("Go"), &["b".into(), "a".into()], &c),
            "document order doesn't matter"
        );
        assert_ne!(k, set_key(2, &setup("Go"), &["a".into(), "b".into()], &c), "profile");
        assert_ne!(
            k,
            set_key(1, &setup("Go!"), &["a".into(), "b".into()], &c),
            "job description"
        );
        assert_ne!(
            k,
            set_key(1, &setup("Go"), &["a".into(), "c".into()], &c),
            "a document's text"
        );
        let mut c2 = ctx();
        c2.settings.response_length = crate::settings::ResponseLength::Detailed;
        assert_ne!(k, set_key(1, &setup("Go"), &["a".into(), "b".into()], &c2), "length");
        let mut c3 = ctx();
        c3.settings.language = "German".into();
        assert_ne!(k, set_key(1, &setup("Go"), &["a".into(), "b".into()], &c3), "language");
    }

    #[test]
    fn question_lines_are_cleaned() {
        let q = parse_questions("1. Tell me about yourself.\n2) Why Acme?\n- Why do you want this role?\n\nOk\n\"Tell me about yourself.\"\n", 30);
        assert_eq!(q, vec!["Tell me about yourself.", "Why do you want this role?"]);
    }

    fn sim(clock: crate::clock::SessionClock) -> Arc<SimProvider> {
        Arc::new(SimProvider::new(
            SimConfig {
                first_token: Latency::fixed(300.0),
                cold_connect: Latency::fixed(0.0),
                tokens_per_s: 200.0,
                ..SimConfig::default()
            },
            clock,
        ))
    }

    async fn collect(mut rx: mpsc::Receiver<PrepareEvent>) -> Vec<PrepareEvent> {
        let mut v = Vec::new();
        while let Some(e) = rx.recv().await {
            let done = matches!(e, PrepareEvent::Done { .. });
            v.push(e);
            if done {
                break;
            }
        }
        v
    }

    #[tokio::test(start_paused = true)]
    async fn generates_thirty_items_and_stores_them_once() {
        let clock = crate::clock::SessionClock::start();
        let p = sim(clock);
        let s = Store::memory().unwrap();
        let g = Arc::new(Grounding::build(&s, 0, &[], "").unwrap());
        let (tx, rx) = mpsc::channel(256);
        let task = tokio::spawn(generate(
            p.clone(),
            ctx(),
            g.clone(),
            vec![],
            TOKEN_CAP,
            CancellationToken::new(),
            tx,
        ));
        let evs = collect(rx).await;
        let usage = task.await.unwrap();
        let items: Vec<&PreparedItem> = evs
            .iter()
            .filter_map(|e| match e {
                PrepareEvent::Item(i) => Some(i),
                _ => None,
            })
            .collect();
        assert_eq!(items.len(), SET_SIZE);
        assert!(matches!(
            evs.last(),
            Some(PrepareEvent::Done {
                status: SetStatus::Ready,
                ..
            })
        ));
        assert_eq!(
            p.stats.requests.load(std::sync::atomic::Ordering::Relaxed),
            1 + SET_SIZE as u64
        );
        assert!(usage.total() > 0);

        // Stored, then a second generation for the same key costs nothing.
        let key = "k1";
        let p0 = crate::profiles::create(&s, "Alex").unwrap();
        store::create_or_get(&s, key, p0.id, SET_SIZE as u32).unwrap();
        let qs: Vec<String> = items.iter().map(|i| i.question.clone()).collect();
        store::save_questions(&s, key, &qs).unwrap();
        for i in &items {
            store::save_answer(&s, key, i).unwrap();
        }
        let stored = store::items(&s, key).unwrap();
        assert_eq!(stored.iter().filter(|i| i.answer.is_some()).count(), SET_SIZE);
        assert_eq!(store::progress(&s, key).unwrap().ready, SET_SIZE as u32);
        let (tx, rx) = mpsc::channel(256);
        let before = p.stats.requests.load(std::sync::atomic::Ordering::Relaxed);
        tokio::spawn(generate(
            p.clone(),
            ctx(),
            g,
            stored,
            TOKEN_CAP,
            CancellationToken::new(),
            tx,
        ));
        let evs = collect(rx).await;
        assert!(matches!(
            evs.last(),
            Some(PrepareEvent::Done {
                status: SetStatus::Ready,
                ..
            })
        ));
        assert_eq!(
            p.stats.requests.load(std::sync::atomic::Ordering::Relaxed),
            before,
            "nothing paid twice"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn stops_at_the_cap_and_when_cancelled_and_resumes() {
        let clock = crate::clock::SessionClock::start();
        let p = sim(clock);
        let s = Store::memory().unwrap();
        let g = Arc::new(Grounding::build(&s, 0, &[], "").unwrap());
        // A tiny cap: stops early, partial.
        let (tx, rx) = mpsc::channel(256);
        tokio::spawn(generate(
            p.clone(),
            ctx(),
            g.clone(),
            vec![],
            2_000,
            CancellationToken::new(),
            tx,
        ));
        let evs = collect(rx).await;
        let n = evs.iter().filter(|e| matches!(e, PrepareEvent::Item(_))).count();
        assert!(n < SET_SIZE, "{n}");
        assert!(matches!(
            evs.last(),
            Some(PrepareEvent::Done {
                status: SetStatus::Partial,
                ..
            })
        ));

        // Cancelled after the questions arrive: stopped.
        let cancel = CancellationToken::new();
        let (tx, mut rx) = mpsc::channel(256);
        tokio::spawn(generate(
            p.clone(),
            ctx(),
            g.clone(),
            vec![],
            TOKEN_CAP,
            cancel.clone(),
            tx,
        ));
        let mut items = Vec::new();
        let mut questions = Vec::new();
        let status = loop {
            match rx.recv().await.unwrap() {
                PrepareEvent::Questions(q) => questions = q,
                PrepareEvent::Item(i) => {
                    items.push(i);
                    if items.len() == 3 {
                        cancel.cancel();
                    }
                }
                PrepareEvent::Done { status, .. } => break status,
                PrepareEvent::Request(_) => {}
            }
        };
        assert_eq!(status, SetStatus::Stopped);
        assert!(items.len() < SET_SIZE);

        // Resume with what was stored: only the missing answers are paid.
        let mut existing: Vec<PreparedItem> = questions
            .iter()
            .enumerate()
            .map(|(o, q)| PreparedItem {
                ord: o as u32,
                question: q.clone(),
                answer: None,
                sources: vec![],
            })
            .collect();
        for i in &items {
            existing[i.ord as usize] = i.clone();
        }
        let before = p.stats.requests.load(std::sync::atomic::Ordering::Relaxed);
        let (tx, rx) = mpsc::channel(256);
        tokio::spawn(generate(
            p.clone(),
            ctx(),
            g,
            existing,
            TOKEN_CAP,
            CancellationToken::new(),
            tx,
        ));
        let evs = collect(rx).await;
        let paid = p.stats.requests.load(std::sync::atomic::Ordering::Relaxed) - before;
        assert_eq!(
            paid as usize,
            SET_SIZE - items.len(),
            "no question list again, no answer twice"
        );
        assert!(matches!(
            evs.last(),
            Some(PrepareEvent::Done {
                status: SetStatus::Ready,
                ..
            })
        ));
    }
}
