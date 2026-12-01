//! The live part of a session (M5): the answer engine, its provider, the bar's
//! answer cards and paint reports, the latency records, and prepared-answer
//! generation from the setup sheet.
//!
//! Until M4 detects questions in the audio, the engine is fed by Ask: a
//! question typed in the bar is answered like a detected one.

use crate::ipc::events;
use crate::state::AppState;
use bc_core::answer::engine::{Engine, EngineConfig, Input, Output};
use bc_core::answer::prepare::{self, PrepareEvent, PrepareProgress, SetStatus, TOKEN_CAP};
use bc_core::answer::prompts::SessionContext;
use bc_core::audio::Source;
use bc_core::clock::SessionClock;
use bc_core::detect::QuestionEvent;
use bc_core::grounding::Grounding;
use bc_core::provider::llm::{FailReason, LlmEvent, LlmProvider, LlmRequest, Outcome, RequestTiming};
use bc_core::provider::stream::OpenAiStream;
use bc_core::sessions::{SessionKind, SessionSetup};
use bc_core::store::Store;
use bc_core::{documents, metrics, profiles, secrets, settings};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// The running engine of the live session.
pub struct LiveEngine {
    pub tx: mpsc::Sender<Input>,
    pub clock: SessionClock,
    next_utterance: AtomicU64,
}

/// The prepared-set generation the setup sheet (or the session) owns.
pub struct PrepareJob {
    pub key: String,
    cancel: CancellationToken,
    /// Set once a session started with this set: generation carries on and
    /// feeds the engine.
    engine: Arc<Mutex<Option<mpsc::Sender<Input>>>>,
}

/// Run tokio work from a synchronous command (they run on the main thread).
fn rt() -> tokio::runtime::EnterGuard<'static> {
    static HANDLE: std::sync::OnceLock<tokio::runtime::Handle> = std::sync::OnceLock::new();
    HANDLE
        .get_or_init(|| tauri::async_runtime::handle().inner().clone())
        .enter()
}

/// A provider for when no key is stored: every request fails with NoKey,
/// so the card says so instead of waiting forever.
struct NoKey {
    clock: SessionClock,
}

impl LlmProvider for NoKey {
    fn stream(&self, req: LlmRequest, _cancel: CancellationToken) -> mpsc::Receiver<LlmEvent> {
        let (tx, rx) = mpsc::channel(1);
        let mut t = RequestTiming::new(&req, &self.clock);
        t.outcome = Outcome::Failed {
            reason: FailReason::NoKey,
        };
        let _ = tx.try_send(LlmEvent::End(t));
        rx
    }
}

fn provider(state: &AppState, clock: SessionClock) -> Arc<dyn LlmProvider> {
    let key = secrets::api_key(&state.store.lock().unwrap()).ok().flatten();
    match key.and_then(|k| OpenAiStream::new(state.provider.base(), k, clock).ok()) {
        Some(p) => Arc::new(p),
        None => Arc::new(NoKey { clock }),
    }
}

fn selected_docs(setup: &SessionSetup) -> Vec<i64> {
    match setup {
        SessionSetup::Interview { documents, .. }
        | SessionSetup::Coding { documents, .. }
        | SessionSetup::Meeting { documents, .. } => documents.clone(),
        SessionSetup::Assessment { .. } => vec![],
    }
}

/// The session's grounding and fixed prompt context.
pub fn context(store: &Store, profile_id: i64, setup: &SessionSetup) -> bc_core::Result<(Grounding, SessionContext)> {
    let jd = match setup {
        SessionSetup::Interview { job_description, .. } => job_description.clone(),
        _ => String::new(),
    };
    let g = Grounding::build(store, profile_id, &selected_docs(setup), &jd)?;
    let name = profiles::get(store, profile_id)?.name;
    let s = settings::load(store)?;
    let (mode, scenario, custom, company, position, title) = match setup {
        SessionSetup::Interview {
            mode,
            scenario,
            custom_prompt,
            company,
            position,
            ..
        } => (
            *mode,
            *scenario,
            custom_prompt.clone(),
            company.clone(),
            position.clone(),
            String::new(),
        ),
        SessionSetup::Meeting { title, .. } => (
            bc_core::sessions::SetupMode::Quick,
            bc_core::sessions::Scenario::General,
            String::new(),
            String::new(),
            String::new(),
            title.clone(),
        ),
        _ => (
            bc_core::sessions::SetupMode::Quick,
            bc_core::sessions::Scenario::SoftwareEngineering,
            String::new(),
            String::new(),
            String::new(),
            String::new(),
        ),
    };
    let ctx = SessionContext {
        name,
        kind: setup.kind(),
        mode,
        scenario,
        custom_prompt: custom,
        company,
        position,
        meeting_title: title,
        profile_summary: g.profile_summary.clone(),
        role_requirements: g.role_requirements.clone(),
        settings: s,
    };
    Ok((g, ctx))
}

fn key_for(store: &Store, profile_id: i64, setup: &SessionSetup, ctx: &SessionContext) -> bc_core::Result<String> {
    let hashes = selected_docs(setup)
        .iter()
        .map(|d| documents::hash_of(store, *d))
        .collect::<bc_core::Result<Vec<_>>>()?;
    Ok(prepare::set_key(profile_id, setup, &hashes, ctx))
}

// ---- prepared answers ----------------------------------------------------------------

/// Start (or reuse) the prepared set for this sheet. Never starts without a
/// key; an unchanged sheet reuses its set; a changed one stops the old
/// generation (its partial set is kept and resumes if the sheet comes back).
pub fn prepare_start(app: &AppHandle, profile_id: i64, setup: SessionSetup) -> bc_core::Result<PrepareProgress> {
    let state = app.state::<AppState>();
    if !prepare::applies(setup.kind()) {
        return Ok(PrepareProgress {
            key: String::new(),
            ready: 0,
            planned: 0,
            status: SetStatus::Ready,
        });
    }
    let (grounding, ctx) = context(&state.store.lock().unwrap(), profile_id, &setup)?;
    let key = key_for(&state.store.lock().unwrap(), profile_id, &setup, &ctx)?;
    if secrets::api_key(&state.store.lock().unwrap())?.is_none() {
        return Ok(PrepareProgress {
            key,
            ready: 0,
            planned: prepare::SET_SIZE as u32,
            status: SetStatus::NoKey,
        });
    }
    {
        let mut job = state.prepare.lock().unwrap();
        if let Some(j) = job.as_ref() {
            if j.key == key && !j.cancel.is_cancelled() {
                return prepare::store::progress(&state.store.lock().unwrap(), &key);
            }
            if j.engine.lock().unwrap().is_none() {
                j.cancel.cancel();
            }
        }
        *job = None;
    }
    let progress =
        prepare::store::create_or_get(&state.store.lock().unwrap(), &key, profile_id, prepare::SET_SIZE as u32)?;
    if progress.status == SetStatus::Ready {
        return Ok(progress);
    }
    let existing = prepare::store::items(&state.store.lock().unwrap(), &key)?;
    prepare::store::set_status(&state.store.lock().unwrap(), &key, SetStatus::Generating)?;
    let cancel = CancellationToken::new();
    let engine: Arc<Mutex<Option<mpsc::Sender<Input>>>> = Arc::default();
    *state.prepare.lock().unwrap() = Some(PrepareJob {
        key: key.clone(),
        cancel: cancel.clone(),
        engine: engine.clone(),
    });
    let _g = rt();
    let clock = SessionClock::start();
    let provider = provider(&state, clock);
    let (tx, mut rx) = mpsc::channel(256);
    tokio::spawn(prepare::generate(
        provider,
        ctx,
        Arc::new(grounding),
        existing,
        TOKEN_CAP,
        cancel,
        tx,
    ));
    let app2 = app.clone();
    let key2 = key.clone();
    tokio::spawn(async move {
        while let Some(ev) = rx.recv().await {
            let state = app2.state::<AppState>();
            let store = state.store.lock().unwrap();
            match ev {
                PrepareEvent::Questions(q) => {
                    let _ = prepare::store::save_questions(&store, &key2, &q);
                }
                PrepareEvent::Item(item) => {
                    let _ = prepare::store::save_answer(&store, &key2, &item);
                    if let Some(tx) = engine.lock().unwrap().clone() {
                        let _ = tx.try_send(Input::Prepared(item));
                    }
                }
                PrepareEvent::Request(t) => {
                    let _ = prepare::store::add_usage(
                        &store,
                        &key2,
                        &prepare::SetUsage {
                            input_tokens: t.usage.input_tokens as u64,
                            cached_input_tokens: t.usage.cached_input_tokens as u64,
                            output_tokens: t.usage.output_tokens as u64,
                        },
                    );
                }
                PrepareEvent::Done { status, .. } => {
                    let _ = prepare::store::set_status(&store, &key2, status);
                }
            }
            if let Ok(p) = prepare::store::progress(&store, &key2) {
                let _ = app2.emit(events::PREPARE_PROGRESS, p);
            }
        }
    });
    Ok(progress)
}

/// The sheet was left without starting: stop generating (kept; resumes if
/// the same sheet comes back).
pub fn prepare_stop(app: &AppHandle, key: &str) {
    let state = app.state::<AppState>();
    let mut job = state.prepare.lock().unwrap();
    if let Some(j) = job.as_ref() {
        if j.key == key && j.engine.lock().unwrap().is_none() {
            j.cancel.cancel();
            *job = None;
        }
    }
}

// ---- the engine ---------------------------------------------------------------------------

/// Start the engine for a session that just started.
pub fn start_engine(app: &AppHandle, session_id: i64, profile_id: i64, setup: &SessionSetup) -> bc_core::Result<()> {
    let state = app.state::<AppState>();
    if setup.kind() == SessionKind::Assessment {
        return Ok(()); // screenshot answers are M6
    }
    let (grounding, ctx) = context(&state.store.lock().unwrap(), profile_id, setup)?;
    let key = key_for(&state.store.lock().unwrap(), profile_id, setup, &ctx)?;
    let _g = rt();
    let clock = SessionClock::start();
    let provider = provider(&state, clock);
    let (tx, mut rx, _handle) = Engine::spawn(
        EngineConfig {
            session_id: Some(session_id),
            ..EngineConfig::default()
        },
        ctx,
        Arc::new(grounding),
        provider,
        clock,
    );
    // Prepared answers are stored with the session, and the ready ones go to
    // the engine now; a running generation for this set feeds it the rest.
    {
        let store = state.store.lock().unwrap();
        if prepare::store::progress(&store, &key).is_ok() {
            let _ = prepare::store::link_session(&store, session_id, &key);
            for item in prepare::store::items(&store, &key)? {
                if item.answer.is_some() {
                    let _ = tx.try_send(Input::Prepared(item));
                }
            }
        }
    }
    if let Some(j) = state.prepare.lock().unwrap().as_ref() {
        if j.key == key {
            *j.engine.lock().unwrap() = Some(tx.clone());
        }
    }
    let app2 = app.clone();
    tokio::spawn(async move {
        while let Some(o) = rx.recv().await {
            match o {
                Output::Card(c) => {
                    let _ = app2.emit(events::ANSWER_CARD, c);
                }
                Output::Latency(mut rec) => {
                    rec.detail.insert(
                        "cross_process_handbacks".into(),
                        serde_json::json!(bc_stealth::typing::cross_process_bounces()),
                    );
                    let state = app2.state::<AppState>();
                    let _ = metrics::record(&state.store.lock().unwrap(), &rec);
                }
                Output::Request(t) => {
                    tracing::debug!(id = t.request_id, purpose = ?t.purpose, outcome = ?t.outcome, "request");
                }
            }
        }
    });
    *state.engine.lock().unwrap() = Some(LiveEngine {
        tx,
        clock,
        next_utterance: AtomicU64::new(1),
    });
    Ok(())
}

/// End the engine and any generation with the session.
pub fn stop_engine(app: &AppHandle) {
    let state = app.state::<AppState>();
    let engine = state.engine.lock().unwrap().take();
    if let Some(e) = engine {
        let _ = e.tx.try_send(Input::Stop);
    }
    let job = state.prepare.lock().unwrap().take();
    if let Some(j) = job {
        j.cancel.cancel();
    }
}

/// A question typed in Ask: answered like a detected, finished one.
pub fn ask(app: &AppHandle, text: &str) -> bool {
    let state = app.state::<AppState>();
    let guard = state.engine.lock().unwrap();
    let Some(e) = guard.as_ref() else { return false };
    let now = e.clock.now_ms() as i64;
    let u = 1_000_000 + e.next_utterance.fetch_add(1, Ordering::Relaxed);
    e.tx.try_send(Input::Event(QuestionEvent {
        utterance: u,
        source: Source::Them,
        text: text.trim().to_string(),
        is_final: true,
        is_question: true,
        complete: true,
        confidence: 1.0,
        spoken_start_ms: now,
        spoken_end_ms: now,
        emitted_ms: now,
        corrects: None,
    }))
    .is_ok()
}

/// The bar painted a card's first sentence.
pub fn painted(app: &AppHandle, card: u64, rev: u32) {
    let state = app.state::<AppState>();
    let guard = state.engine.lock().unwrap();
    if let Some(e) = guard.as_ref() {
        let at_ms = e.clock.now_ms();
        let _ = e.tx.try_send(Input::Painted { card, rev, at_ms });
    }
    drop(guard);
}
