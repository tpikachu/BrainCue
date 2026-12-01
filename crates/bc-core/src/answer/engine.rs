//! The answer engine (PLAN §4): question events in, answer cards out, with
//! the three layers in order: prepared answers matched early, speculative
//! requests, fresh requests. It's an actor: one task owns all session state,
//! and everything arrives on its one channel — question events, stream text,
//! request ends and paint reports.
//!
//! **No stale answer, by construction.** A card has a generation: replacing
//! its content (a different match, a cancelled speculative request, a
//! correction) bumps it and cancels the old request. Text that arrives for an
//! older generation is dropped, and the bar draws only the newest revision.
//!
//! One card per question: interim updates, the final, and a correcting
//! utterance (`corrects`) all land on the same card.

use super::format::{parse, AnswerView};
use super::matcher::{match_tokens, MatchRule, Matcher};
use super::prompts::{user_prompt, SessionContext};
use crate::audio::Source;
use crate::clock::SessionClock;
use crate::detect::QuestionEvent;
use crate::grounding::{Grounding, Passage, SourceRef};
use crate::metrics::{AnswerPath, LatencyRecord};
use crate::provider::llm::{FailReason, LlmEvent, LlmProvider, LlmRequest, Outcome, Purpose, RequestTiming};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

/// A prepared question and, once generated, its answer.
#[derive(Clone, Debug, PartialEq)]
pub struct PreparedItem {
    pub ord: u32,
    pub question: String,
    pub answer: Option<String>,
    pub sources: Vec<SourceRef>,
}

#[derive(Clone, Debug)]
pub struct EngineConfig {
    pub rule: MatchRule,
    /// Words a complete question needs before a speculative request starts.
    pub min_speculative_words: usize,
    /// Word overlap (Jaccard on content words) below which the final question
    /// differs materially from the speculative one.
    pub same_question: f64,
    /// When set, the engine reports its own paints this long after the first
    /// sentence is ready (tests and the benchmark; the app's bar reports real
    /// paints).
    pub auto_paint_ms: Option<f64>,
    pub session_id: Option<i64>,
}

impl Default for EngineConfig {
    fn default() -> Self {
        EngineConfig {
            rule: MatchRule::default(),
            min_speculative_words: 4,
            same_question: 0.7,
            auto_paint_ms: None,
            session_id: None,
        }
    }
}

/// What the bar is told. `rev` grows with every change of content.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub struct CardUpdate {
    #[ts(type = "number")]
    pub card: u64,
    pub rev: u32,
    pub path: Option<AnswerPath>,
    pub view: AnswerView,
    pub sources: Vec<SourceRef>,
    pub state: CardState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub enum CardState {
    /// A request is running; no text yet.
    Waiting,
    Streaming,
    Done,
    Failed,
    /// The question turned out not to be one: the card is withdrawn.
    Withdrawn,
}

#[derive(Debug)]
pub enum Input {
    Event(QuestionEvent),
    /// A prepared item became ready (or the whole set was loaded).
    Prepared(PreparedItem),
    /// The bar painted `rev` of `card`'s first sentence at `at_ms`.
    Painted {
        card: u64,
        rev: u32,
        at_ms: f64,
    },
    Delta {
        card: u64,
        gen: u64,
        text: String,
    },
    End {
        card: u64,
        gen: u64,
        timing: Box<RequestTiming>,
    },
    Stop,
}

#[derive(Clone, Debug)]
pub enum Output {
    Card(CardUpdate),
    /// Every request's timing, cancelled and failed ones included.
    Request(RequestTiming),
    /// One per answered question, when its first sentence was painted.
    Latency(LatencyRecord),
}

/// Counts across the session (tokens include estimates for cancelled ones).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct EngineStats {
    pub questions: u32,
    pub early_matches: u32,
    pub prepared_matches: u32,
    pub speculative_started: u32,
    pub speculative_kept: u32,
    pub cancelled: u32,
    pub fresh: u32,
    pub failed: u32,
    pub replaced_matches: u32,
    pub withdrawn: u32,
    pub stale_deltas_dropped: u32,
    pub speculative_input_tokens: u64,
    pub speculative_output_tokens: u64,
    pub cancelled_input_tokens: u64,
    pub cancelled_output_tokens: u64,
}

#[derive(Debug)]
enum Content {
    None,
    Match {
        index: usize,
        early: bool,
    },
    Request {
        speculative: bool,
        text_asked: String,
        given: Vec<Passage>,
        text: String,
        cancel: CancellationToken,
        done: bool,
        timing: Option<Box<RequestTiming>>,
    },
}

#[derive(Debug)]
struct Card {
    id: u64,
    rev: u32,
    gen: u64,
    content: Content,
    /// End of the question (VAD), once the final arrived.
    question_end_ms: Option<f64>,
    final_seen: bool,
    /// The first time the CURRENT content's first sentence was painted.
    painted_ms: Option<f64>,
    /// The rev that's been reported as ready to paint (first sentence).
    ready_rev: Option<u32>,
    recorded: bool,
    revisions: u32,
    cancelled_here: u32,
    technical: bool,
    state: CardState,
}

pub struct Engine {
    cfg: EngineConfig,
    ctx: SessionContext,
    system: String,
    grounding: Arc<Grounding>,
    provider: Arc<dyn LlmProvider>,
    clock: SessionClock,
    prepared: Vec<PreparedItem>,
    /// Ready items only, in the matcher's order.
    ready: Vec<usize>,
    matcher: Option<Matcher>,
    cards: HashMap<u64, Card>,
    /// utterance → card
    utterances: HashMap<u64, u64>,
    next_card: u64,
    next_gen: u64,
    next_request: u64,
    warmed: HashSet<u64>,
    tx_self: mpsc::Sender<Input>,
    out: mpsc::Sender<Output>,
    pub stats: EngineStats,
}

impl Engine {
    /// Start the engine; returns its input and output channels, and a handle
    /// that resolves to the final stats when it stops.
    pub fn spawn(
        cfg: EngineConfig,
        ctx: SessionContext,
        grounding: Arc<Grounding>,
        provider: Arc<dyn LlmProvider>,
        clock: SessionClock,
    ) -> (
        mpsc::Sender<Input>,
        mpsc::Receiver<Output>,
        tokio::task::JoinHandle<EngineStats>,
    ) {
        let (tx, mut rx) = mpsc::channel::<Input>(1024);
        let (out, out_rx) = mpsc::channel::<Output>(4096);
        let system = ctx.system_prompt();
        let mut e = Engine {
            cfg,
            ctx,
            system,
            grounding,
            provider,
            clock,
            prepared: Vec::new(),
            ready: Vec::new(),
            matcher: None,
            cards: HashMap::new(),
            utterances: HashMap::new(),
            next_card: 1,
            next_gen: 1,
            next_request: 1,
            warmed: HashSet::new(),
            tx_self: tx.clone(),
            out,
            stats: EngineStats::default(),
        };
        let handle = tokio::spawn(async move {
            while let Some(i) = rx.recv().await {
                if matches!(i, Input::Stop) {
                    break;
                }
                e.handle(i).await;
            }
            for c in e.cards.values() {
                if let Content::Request { cancel, .. } = &c.content {
                    cancel.cancel();
                }
            }
            e.stats
        });
        (tx, out_rx, handle)
    }

    async fn emit(&self, o: Output) {
        let _ = self.out.send(o).await;
    }

    async fn handle(&mut self, i: Input) {
        match i {
            Input::Event(e) => self.on_event(e).await,
            Input::Prepared(item) => self.on_prepared(item),
            Input::Painted { card, rev, at_ms } => self.on_painted(card, rev, at_ms).await,
            Input::Delta { card, gen, text } => self.on_delta(card, gen, text).await,
            Input::End { card, gen, timing } => self.on_end(card, gen, *timing).await,
            Input::Stop => {}
        }
    }

    fn on_prepared(&mut self, item: PreparedItem) {
        match self.prepared.iter_mut().find(|p| p.ord == item.ord) {
            Some(p) => *p = item,
            None => self.prepared.push(item),
        }
        self.ready = (0..self.prepared.len())
            .filter(|&i| self.prepared[i].answer.is_some())
            .collect();
        self.matcher = (!self.ready.is_empty()).then(|| {
            Matcher::new(
                self.ready.iter().map(|&i| self.prepared[i].question.as_str()),
                self.cfg.rule,
            )
        });
    }

    fn check(&self, text: &str) -> Option<usize> {
        self.matcher.as_ref()?.check(text).map(|m| self.ready[m.index])
    }

    async fn on_event(&mut self, e: QuestionEvent) {
        if e.source == Source::Me {
            return;
        }
        // Warm the connection when the other side starts speaking.
        if self.warmed.insert(e.utterance) {
            self.provider.warm();
        }
        // The card: a correction lands on the question it corrects. Its first
        // event starts the card over: the old answer is cleared at once (it
        // answers the wrong question) and the correction is answered as a new
        // question on the same card.
        let mut is_correction = false;
        let card_id = match e.corrects.and_then(|u| self.utterances.get(&u).copied()) {
            Some(c) => {
                if self.utterances.insert(e.utterance, c).is_none() {
                    is_correction = true;
                }
                c
            }
            None => match self.utterances.get(&e.utterance) {
                Some(&c) => c,
                None => {
                    if !e.is_question {
                        return;
                    }
                    let id = self.next_card;
                    self.next_card += 1;
                    self.stats.questions += 1;
                    self.utterances.insert(e.utterance, id);
                    self.cards.insert(
                        id,
                        Card {
                            id,
                            rev: 0,
                            gen: 0,
                            content: Content::None,
                            question_end_ms: None,
                            final_seen: false,
                            painted_ms: None,
                            ready_rev: None,
                            recorded: false,
                            revisions: 0,
                            cancelled_here: 0,
                            technical: is_technical(&e.text),
                            state: CardState::Waiting,
                        },
                    );
                    id
                }
            },
        };
        if is_correction {
            if let Some(c) = self.cards.get_mut(&card_id) {
                c.final_seen = false;
                c.question_end_ms = None;
                c.recorded = false;
                c.technical = is_technical(&e.text);
            }
            self.replace(card_id, Content::None).await;
            self.push_card(card_id, None).await;
        }

        if !e.is_question {
            // Withdraw an early match or a running request.
            let withdraw = self
                .cards
                .get(&card_id)
                .is_some_and(|c| !matches!(c.content, Content::None));
            if withdraw && (e.is_final || e.confidence < 0.3) {
                self.replace(card_id, Content::None).await;
                if let Some(c) = self.cards.get_mut(&card_id) {
                    c.state = CardState::Withdrawn;
                }
                self.stats.withdrawn += 1;
                self.push_card(card_id, None).await;
            }
            return;
        }

        if e.is_final {
            if let Some(c) = self.cards.get_mut(&card_id) {
                c.final_seen = true;
                c.question_end_ms = Some(e.spoken_end_ms as f64);
            }
        }

        let matched = self.check(&e.text);
        let current = self.current_kind(card_id);
        match (matched, current, e.is_final) {
            // A match: show it unless it's already shown.
            (Some(idx), Kind::Match(shown), fin) if shown == idx => {
                if fin {
                    self.maybe_record(card_id).await;
                }
            }
            (Some(idx), kind, fin) => {
                if matches!(kind, Kind::Match(_)) {
                    self.stats.replaced_matches += 1;
                }
                let early = !fin;
                if early {
                    self.stats.early_matches += 1;
                } else {
                    self.stats.prepared_matches += 1;
                }
                self.replace(card_id, Content::Match { index: idx, early }).await;
                self.show_match(card_id, idx).await;
            }
            // No match on the final: decide what the shown content is worth.
            (None, kind, true) => match kind {
                Kind::Match(idx) => {
                    // Keep a shown match only if the final still reads as that
                    // question (a looser bar than showing one).
                    let keep = self.matcher.as_ref().is_some_and(|m| {
                        let (s, _) = m.scores(&e.text);
                        let pos = self.ready.iter().position(|&r| r == idx).unwrap_or(usize::MAX);
                        s.get(pos).is_some_and(|&v| v >= self.cfg.rule.threshold * 0.8)
                    });
                    if !keep {
                        self.stats.replaced_matches += 1;
                        self.start_request(card_id, &e.text, false).await;
                    } else {
                        self.maybe_record(card_id).await;
                    }
                }
                Kind::Request {
                    speculative: true,
                    asked,
                } => {
                    if similarity(&asked, &e.text) >= self.cfg.same_question {
                        self.stats.speculative_kept += 1;
                        self.maybe_record(card_id).await;
                    } else {
                        self.start_request(card_id, &e.text, false).await;
                    }
                }
                Kind::Request { speculative: false, .. } => {
                    self.maybe_record(card_id).await;
                }
                _ => self.start_request(card_id, &e.text, false).await,
            },
            // No match yet, still being asked: speculate when it's complete.
            (None, Kind::None, false)
                if e.complete && match_tokens(&e.text).len() >= self.cfg.min_speculative_words =>
            {
                self.start_request(card_id, &e.text, true).await;
            }
            (
                None,
                Kind::Request {
                    speculative: true,
                    asked,
                },
                false,
            ) if e.complete && similarity(&asked, &e.text) < self.cfg.same_question => {
                // The question grew a lot: re-speculate on the fuller text.
                self.start_request(card_id, &e.text, true).await;
            }
            _ => {}
        }
    }

    fn current_kind(&self, card: u64) -> Kind {
        match self.cards.get(&card).map(|c| &c.content) {
            Some(Content::Match { index, .. }) => Kind::Match(*index),
            Some(Content::Request {
                speculative,
                text_asked,
                ..
            }) => Kind::Request {
                speculative: *speculative,
                asked: text_asked.clone(),
            },
            _ => Kind::None,
        }
    }

    /// New content for a card: cancel what was running, bump the generation.
    async fn replace(&mut self, card: u64, content: Content) {
        let gen = self.next_gen;
        self.next_gen += 1;
        let Some(c) = self.cards.get_mut(&card) else { return };
        if let Content::Request {
            cancel,
            done,
            speculative,
            ..
        } = &c.content
        {
            if !*done {
                cancel.cancel();
                c.cancelled_here += 1;
                self.stats.cancelled += 1;
                let _ = speculative;
            }
        }
        c.gen = gen;
        c.rev += 1;
        c.revisions += 1;
        c.content = content;
        c.painted_ms = None;
        c.ready_rev = None;
        c.state = CardState::Waiting;
    }

    async fn show_match(&mut self, card: u64, idx: usize) {
        let item = self.prepared[idx].clone();
        let text = item.answer.clone().unwrap_or_default();
        let view = parse(&text, true);
        if let Some(c) = self.cards.get_mut(&card) {
            c.state = CardState::Done;
        }
        let early = matches!(
            self.cards.get(&card).map(|c| &c.content),
            Some(Content::Match { early: true, .. })
        );
        let path = if early {
            AnswerPath::EarlyMatch
        } else {
            AnswerPath::Prepared
        };
        self.push_view(card, Some(path), view, item.sources.clone()).await;
        self.first_sentence_ready(card).await;
        self.maybe_record(card).await;
    }

    async fn start_request(&mut self, card: u64, question: &str, speculative: bool) {
        let given = self.grounding.for_question(question);
        let req = LlmRequest {
            id: self.next_request,
            purpose: if speculative {
                Purpose::Speculative
            } else {
                Purpose::Fresh
            },
            model: self.ctx.settings.answer_model.clone(),
            system: self.system.clone(),
            user: user_prompt(question, &given.iter().map(|p| p.prompt_source()).collect::<Vec<_>>()),
            max_output_tokens: self.ctx.max_output_tokens(),
        };
        self.next_request += 1;
        if speculative {
            self.stats.speculative_started += 1;
        } else {
            self.stats.fresh += 1;
        }
        let cancel = CancellationToken::new();
        self.replace(
            card,
            Content::Request {
                speculative,
                text_asked: question.to_string(),
                given,
                text: String::new(),
                cancel: cancel.clone(),
                done: false,
                timing: None,
            },
        )
        .await;
        let gen = self.cards.get(&card).map(|c| c.gen).unwrap_or(0);
        self.push_card(
            card,
            Some(if speculative {
                AnswerPath::Speculative
            } else {
                AnswerPath::Fresh
            }),
        )
        .await;
        let mut rx = self.provider.stream(req, cancel);
        let tx = self.tx_self.clone();
        tokio::spawn(async move {
            while let Some(ev) = rx.recv().await {
                let msg = match ev {
                    LlmEvent::Delta(text) => Input::Delta { card, gen, text },
                    LlmEvent::End(timing) => Input::End {
                        card,
                        gen,
                        timing: Box::new(timing),
                    },
                };
                if tx.send(msg).await.is_err() {
                    break;
                }
            }
        });
    }

    async fn on_delta(&mut self, card: u64, gen: u64, delta: String) {
        let Some(c) = self.cards.get_mut(&card) else { return };
        if c.gen != gen {
            // Text from a replaced request: never shown.
            self.stats.stale_deltas_dropped += 1;
            return;
        }
        let Content::Request { text, speculative, .. } = &mut c.content else {
            return;
        };
        text.push_str(&delta);
        let view = parse(text, false);
        let speculative = *speculative;
        let first = view.first_complete;
        c.state = CardState::Streaming;
        let path = if speculative {
            AnswerPath::Speculative
        } else {
            AnswerPath::Fresh
        };
        let sources = self.sources_for(card, &view);
        self.push_view(card, Some(path), view, sources).await;
        if first {
            self.first_sentence_ready(card).await;
        }
    }

    async fn on_end(&mut self, card: u64, gen: u64, timing: RequestTiming) {
        // Count tokens of every request, the replaced ones too.
        match timing.outcome {
            Outcome::Cancelled { .. } => {
                self.stats.cancelled_input_tokens += timing.usage.input_tokens as u64;
                self.stats.cancelled_output_tokens += timing.usage.output_tokens as u64;
            }
            Outcome::Failed { .. } => self.stats.failed += 1,
            Outcome::Done => {}
        }
        if timing.purpose == Purpose::Speculative {
            self.stats.speculative_input_tokens += timing.usage.input_tokens as u64;
            self.stats.speculative_output_tokens += timing.usage.output_tokens as u64;
        }
        self.emit(Output::Request(timing.clone())).await;
        let Some(c) = self.cards.get_mut(&card) else { return };
        if c.gen != gen {
            return;
        }
        let failed = match &timing.outcome {
            Outcome::Failed { reason } => Some(*reason),
            _ => None,
        };
        let Content::Request {
            text,
            done,
            timing: t,
            speculative,
            ..
        } = &mut c.content
        else {
            return;
        };
        *done = true;
        *t = Some(Box::new(timing));
        let speculative = *speculative;
        let text = text.clone();
        c.state = if failed.is_some() {
            CardState::Failed
        } else {
            CardState::Done
        };
        let view = parse(&text, true);
        let first = view.first_complete && !view.first_line.is_empty();
        let path = if speculative {
            AnswerPath::Speculative
        } else {
            AnswerPath::Fresh
        };
        let sources = self.sources_for(card, &view);
        self.push_view(card, Some(path), view, sources).await;
        if first {
            self.first_sentence_ready(card).await;
        }
        let _ = FailReason::Empty;
        self.maybe_record(card).await;
    }

    fn sources_for(&self, card: u64, view: &AnswerView) -> Vec<SourceRef> {
        match self.cards.get(&card).map(|c| &c.content) {
            Some(Content::Request { given, .. }) => self.grounding.cited(given, &view.marks),
            _ => vec![],
        }
    }

    async fn push_card(&mut self, card: u64, path: Option<AnswerPath>) {
        self.push_view(card, path, AnswerView::default(), vec![]).await;
    }

    async fn push_view(&mut self, card: u64, path: Option<AnswerPath>, view: AnswerView, sources: Vec<SourceRef>) {
        let Some(c) = self.cards.get(&card) else { return };
        let u = CardUpdate {
            card: c.id,
            rev: c.rev,
            path,
            view,
            sources,
            state: c.state,
        };
        self.emit(Output::Card(u)).await;
    }

    /// The current content's first sentence is ready to paint.
    async fn first_sentence_ready(&mut self, card: u64) {
        let Some(c) = self.cards.get_mut(&card) else { return };
        if c.ready_rev == Some(c.rev) {
            return;
        }
        c.ready_rev = Some(c.rev);
        if let Some(delay) = self.cfg.auto_paint_ms {
            let (rev, tx) = (c.rev, self.tx_self.clone());
            let at = self.clock.now_ms() + delay;
            let clock = self.clock;
            tokio::spawn(async move {
                tokio::time::sleep_until(clock.at(at)).await;
                let _ = tx.send(Input::Painted { card, rev, at_ms: at }).await;
            });
        }
    }

    async fn on_painted(&mut self, card: u64, rev: u32, at_ms: f64) {
        let Some(c) = self.cards.get_mut(&card) else { return };
        if c.rev != rev || c.painted_ms.is_some() {
            return; // a paint of replaced content doesn't count
        }
        c.painted_ms = Some(at_ms);
        self.maybe_record(card).await;
    }

    /// Write the latency record once the question has ended and the answer
    /// that stays has been painted (or failed).
    async fn maybe_record(&mut self, card: u64) {
        let Some(c) = self.cards.get_mut(&card) else { return };
        if c.recorded || !c.final_seen {
            return;
        }
        let failed = c.state == CardState::Failed;
        if c.painted_ms.is_none() && !failed {
            return;
        }
        // A request's record waits for its end, so it carries the provider's
        // full timing.
        if matches!(c.content, Content::Request { done: false, .. }) {
            return;
        }
        let (path, timing) = match &c.content {
            Content::Match { early: true, .. } => (AnswerPath::EarlyMatch, None),
            Content::Match { early: false, .. } => (AnswerPath::Prepared, None),
            Content::Request {
                speculative: true,
                timing,
                ..
            } => (AnswerPath::Speculative, timing.as_deref().cloned()),
            Content::Request { timing, .. } => (AnswerPath::Fresh, timing.as_deref().cloned()),
            Content::None => return,
        };
        c.recorded = true;
        let q_end = c.question_end_ms.unwrap_or(0.0);
        let mut detail = serde_json::Map::new();
        let metric = c.painted_ms.map(|p| (p - q_end).max(0.0));
        if let Some(m) = metric {
            detail.insert(
                "end_to_first_sentence_ms".into(),
                serde_json::json!((m * 10.0).round() / 10.0),
            );
        }
        detail.insert(
            "painted_before_end".into(),
            serde_json::json!(c.painted_ms.is_some_and(|p| p < q_end) as u8),
        );
        detail.insert("card".into(), serde_json::json!(c.id));
        detail.insert("revisions".into(), serde_json::json!(c.revisions));
        detail.insert("cancelled".into(), serde_json::json!(c.cancelled_here));
        detail.insert("technical".into(), serde_json::json!(c.technical as u8));
        detail.insert("failed".into(), serde_json::json!(failed as u8));
        if let Some(t) = &timing {
            detail.extend(t.numbers("provider_"));
        }
        let rec = LatencyRecord {
            session_id: self.cfg.session_id,
            path,
            question_end_ms: Some(q_end.round() as i64),
            first_sentence_ms: c.painted_ms.map(|p| p.round() as i64),
            detail,
        };
        self.emit(Output::Latency(rec)).await;
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    None,
    Match(usize),
    Request { speculative: bool, asked: String },
}

/// Jaccard overlap of content words.
pub fn similarity(a: &str, b: &str) -> f64 {
    let a: HashSet<String> = match_tokens(a).into_iter().collect();
    let b: HashSet<String> = match_tokens(b).into_iter().collect();
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    a.intersection(&b).count() as f64 / a.union(&b).count().max(1) as f64
}

/// A rough split for reporting General vs Technical separately (PLAN §4).
pub fn is_technical(q: &str) -> bool {
    const WORDS: &[&str] = &[
        "design",
        "scale",
        "database",
        "api",
        "code",
        "algorithm",
        "thread",
        "process",
        "index",
        "cache",
        "latency",
        "kafka",
        "sql",
        "postgres",
        "kubernetes",
        "cloud",
        "system",
        "architecture",
        "debug",
        "test",
        "deploy",
        "concurrency",
        "consistency",
        "theorem",
        "complexity",
        "service",
        "idempotent",
        "shard",
        "queue",
    ];
    let l = q.to_lowercase();
    WORDS.iter().any(|w| l.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::sim::{Latency, SimConfig, SimProvider};
    use crate::sessions::{Scenario, SessionKind, SetupMode};
    use crate::settings::Settings;
    use crate::store::Store;
    use std::time::Duration;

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

    struct Rig {
        tx: mpsc::Sender<Input>,
        rx: mpsc::Receiver<Output>,
        handle: tokio::task::JoinHandle<EngineStats>,
        clock: SessionClock,
        sim: Arc<SimProvider>,
    }

    fn rig(first_token_ms: f64) -> Rig {
        let clock = SessionClock::start();
        let sim = Arc::new(SimProvider::new(
            SimConfig {
                first_token: Latency::fixed(first_token_ms),
                cold_connect: Latency::fixed(0.0),
                tokens_per_s: 100.0,
                ..SimConfig::default()
            },
            clock,
        ));
        let store = Store::memory().unwrap();
        let g = Arc::new(Grounding::build(&store, 0, &[], "").unwrap());
        let (tx, rx, handle) = Engine::spawn(
            EngineConfig {
                auto_paint_ms: Some(16.0),
                ..EngineConfig::default()
            },
            ctx(),
            g,
            sim.clone(),
            clock,
        );
        Rig {
            tx,
            rx,
            handle,
            clock,
            sim,
        }
    }

    fn ev(u: u64, text: &str, fin: bool, complete: bool, at: i64) -> QuestionEvent {
        QuestionEvent {
            utterance: u,
            source: Source::Them,
            text: text.into(),
            is_final: fin,
            is_question: true,
            complete,
            confidence: 0.9,
            spoken_start_ms: 0,
            spoken_end_ms: at,
            emitted_ms: at,
            corrects: None,
        }
    }

    async fn prepared(tx: &mpsc::Sender<Input>, items: &[(&str, &str)]) {
        for (i, (q, a)) in items.iter().enumerate() {
            tx.send(Input::Prepared(PreparedItem {
                ord: i as u32,
                question: q.to_string(),
                answer: Some(a.to_string()),
                sources: vec![],
            }))
            .await
            .unwrap();
        }
    }

    async fn at(r: &Rig, ms: i64) {
        tokio::time::sleep_until(r.clock.at(ms as f64)).await;
    }

    async fn drain(r: &mut Rig) -> Vec<Output> {
        tokio::time::sleep(Duration::from_millis(5)).await;
        let mut v = Vec::new();
        while let Ok(o) = r.rx.try_recv() {
            v.push(o);
        }
        v
    }

    fn cards(v: &[Output]) -> Vec<CardUpdate> {
        v.iter()
            .filter_map(|o| match o {
                Output::Card(c) => Some(c.clone()),
                _ => None,
            })
            .collect()
    }

    fn latency(v: &[Output]) -> Vec<LatencyRecord> {
        v.iter()
            .filter_map(|o| match o {
                Output::Latency(l) => Some(l.clone()),
                _ => None,
            })
            .collect()
    }

    /// The newest revision per card: what the bar shows.
    fn shown(v: &[CardUpdate]) -> HashMap<u64, CardUpdate> {
        let mut m: HashMap<u64, CardUpdate> = HashMap::new();
        for c in v {
            if m.get(&c.card).is_none_or(|o| c.rev >= o.rev) {
                m.insert(c.card, c.clone());
            }
        }
        m
    }

    const PREP: &[(&str, &str)] = &[
        (
            "How do you make a payment API idempotent?",
            "I use an idempotency key per request and store the result.\n- Retries return the stored result.",
        ),
        (
            "Tell me about the ledger migration from MySQL to Postgres.",
            "I led a zero-downtime move of the ledger to Postgres.\n- Dual writes for two weeks.",
        ),
        (
            "What is your biggest weakness?",
            "I used to take on too much myself.\n- Now I delegate early.",
        ),
    ];

    #[tokio::test(start_paused = true)]
    async fn an_early_match_shows_before_the_question_ends_and_records_zero() {
        let mut r = rig(1500.0);
        prepared(&r.tx, PREP).await;
        at(&r, 1000).await;
        r.tx.send(Input::Event(ev(
            1,
            "How would you make sure a payments API is",
            false,
            false,
            1000,
        )))
        .await
        .unwrap();
        at(&r, 1300).await;
        r.tx.send(Input::Event(ev(
            1,
            "How would you make sure a payments API is idempotent",
            false,
            true,
            1300,
        )))
        .await
        .unwrap();
        at(&r, 2500).await;
        r.tx.send(Input::Event(ev(
            1,
            "How would you make sure a payments API is idempotent so retries are safe",
            true,
            true,
            2500,
        )))
        .await
        .unwrap();
        at(&r, 4000).await;
        let out = drain(&mut r).await;
        let s = shown(&cards(&out));
        assert_eq!(s.len(), 1, "one card");
        let c = &s[&1];
        assert_eq!(c.path, Some(AnswerPath::EarlyMatch));
        assert_eq!(
            c.view.first_line,
            "I use an idempotency key per request and store the result."
        );
        let l = latency(&out);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].path, AnswerPath::EarlyMatch);
        assert_eq!(
            l[0].detail["end_to_first_sentence_ms"], 0.0,
            "painted before the question ended"
        );
        assert_eq!(
            r.sim.stats.requests.load(std::sync::atomic::Ordering::Relaxed),
            0,
            "no request paid"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_matched_answer_is_replaced_when_the_final_question_is_different() {
        let mut r = rig(800.0);
        prepared(&r.tx, PREP).await;
        at(&r, 1000).await;
        r.tx.send(Input::Event(ev(
            2,
            "Tell me about the ledger migration from MySQL",
            false,
            false,
            1000,
        )))
        .await
        .unwrap();
        at(&r, 1200).await;
        let mid = drain(&mut r).await;
        assert_eq!(
            shown(&cards(&mid))[&1].path,
            Some(AnswerPath::EarlyMatch),
            "matched early"
        );
        // The final turns out to be a different question.
        r.tx.send(Input::Event(ev(
            2,
            "Tell me about the ledger migration from MySQL? No wait, what monitoring would you add to a Kubernetes cluster",
            true,
            true,
            2000,
        )))
        .await
        .unwrap();
        at(&r, 5000).await;
        let out = drain(&mut r).await;
        let all: Vec<CardUpdate> = mid
            .iter()
            .chain(out.iter())
            .filter_map(|o| match o {
                Output::Card(c) => Some(c.clone()),
                _ => None,
            })
            .collect();
        let s = shown(&all);
        assert_eq!(s.len(), 1, "never a second card");
        let c = &s[&1];
        assert_eq!(c.path, Some(AnswerPath::Fresh));
        assert!(c.view.first_line.contains("Here is my short answer"), "{:?}", c.view);
        // After the replacement, no update shows the old matched text.
        let last_match_rev = all
            .iter()
            .filter(|c| c.path == Some(AnswerPath::EarlyMatch))
            .map(|c| c.rev)
            .max()
            .unwrap();
        assert!(all
            .iter()
            .filter(|c| c.rev > last_match_rev)
            .all(|c| !c.view.first_line.contains("zero-downtime")));
        let l = latency(&out);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].path, AnswerPath::Fresh);
    }

    #[tokio::test(start_paused = true)]
    async fn a_speculative_request_is_cancelled_mid_stream_and_its_text_never_shown() {
        let mut r = rig(300.0);
        r.sim.answer_for(
            "shard",
            "I shard by tenant id so hot tenants stay apart.
- Routing lives in one lookup table.",
        );
        r.sim.answer_for(
            "notification",
            "Notifications go through a queue with per-device fan-out.
- Retries are idempotent.
- Delivery receipts close the loop.",
        );
        at(&r, 1000).await;
        // Complete enough to speculate; no prepared answers.
        r.tx.send(Input::Event(ev(
            3,
            "How would you design a notification service for mobile",
            false,
            true,
            1000,
        )))
        .await
        .unwrap();
        // Let it stream a few words (first token at ~1300 ms).
        at(&r, 1400).await;
        let mid = drain(&mut r).await;
        assert!(cards(&mid)
            .iter()
            .any(|c| c.state == CardState::Streaming && c.path == Some(AnswerPath::Speculative)));
        // The final is materially different: cancel and replace.
        r.tx.send(Input::Event(ev(
            3,
            "How would you design a notification service? Actually, how do you shard a Postgres database by tenant",
            true,
            true,
            2200,
        )))
        .await
        .unwrap();
        at(&r, 6000).await;
        let out = drain(&mut r).await;
        let after: Vec<CardUpdate> = cards(&out);
        let s = shown(&after);
        assert_eq!(s.len(), 1);
        assert_eq!(s[&1].path, Some(AnswerPath::Fresh));
        assert_eq!(s[&1].view.first_line, "I shard by tenant id so hot tenants stay apart.");
        // Nothing from the speculative request after the replacement rev.
        let fresh_rev = after
            .iter()
            .filter(|c| c.path == Some(AnswerPath::Fresh))
            .map(|c| c.rev)
            .min()
            .unwrap();
        assert!(after
            .iter()
            .filter(|c| c.rev >= fresh_rev)
            .all(|c| c.path == Some(AnswerPath::Fresh)));
        assert!(after
            .iter()
            .filter(|c| c.rev >= fresh_rev)
            .all(|c| !c.view.first_line.contains("queue") && c.view.points.iter().all(|p| !p.contains("idempotent"))));
        let stats = {
            r.tx.send(Input::Stop).await.unwrap();
            r.handle.await.unwrap()
        };
        assert_eq!(stats.speculative_started, 1);
        assert_eq!(stats.cancelled, 1);
        assert!(
            stats.cancelled_input_tokens > 0,
            "a cancelled request's tokens are counted"
        );
        let reqs: Vec<RequestTiming> = mid
            .iter()
            .chain(out.iter())
            .filter_map(|o| match o {
                Output::Request(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
        assert!(reqs
            .iter()
            .any(|t| t.purpose == Purpose::Speculative && t.outcome == Outcome::Cancelled { streaming: true }));
    }

    #[tokio::test(start_paused = true)]
    async fn a_speculative_answer_is_kept_when_the_final_is_the_same_question() {
        let mut r = rig(400.0);
        at(&r, 1000).await;
        r.tx.send(Input::Event(ev(
            4,
            "How would you design a notification service for mobile apps",
            false,
            true,
            1000,
        )))
        .await
        .unwrap();
        at(&r, 1800).await;
        r.tx.send(Input::Event(ev(
            4,
            "How would you design a notification service for mobile apps?",
            true,
            true,
            1800,
        )))
        .await
        .unwrap();
        at(&r, 5000).await;
        let out = drain(&mut r).await;
        let l = latency(&out);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].path, AnswerPath::Speculative);
        r.tx.send(Input::Stop).await.unwrap();
        let st = r.handle.await.unwrap();
        assert_eq!(
            (st.speculative_started, st.speculative_kept, st.cancelled, st.fresh),
            (1, 1, 0, 0)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_fresh_answer_records_its_path_and_provider_timing() {
        let mut r = rig(1000.0);
        at(&r, 500).await;
        r.tx.send(Input::Event(ev(5, "What do you do outside of work?", true, true, 500)))
            .await
            .unwrap();
        at(&r, 4000).await;
        let out = drain(&mut r).await;
        let l = latency(&out);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].path, AnswerPath::Fresh);
        let m = l[0].detail["end_to_first_sentence_ms"].as_f64().unwrap();
        assert!((1000.0..2000.0).contains(&m), "{m}");
        assert!(l[0].detail.contains_key("provider_first_token_ms"));
        assert!(l[0].detail.values().all(|v| v.is_number()), "no text in the record");
    }

    #[tokio::test(start_paused = true)]
    async fn a_correction_replaces_the_answer_on_the_same_card() {
        let mut r = rig(200.0);
        at(&r, 500).await;
        r.tx.send(Input::Event(ev(
            6,
            "How do you approach code reviews?",
            true,
            true,
            500,
        )))
        .await
        .unwrap();
        at(&r, 3000).await;
        let first = drain(&mut r).await;
        assert_eq!(shown(&cards(&first))[&1].state, CardState::Done);
        // The correction arrives as interim updates first, then its final.
        let mut c1 = ev(7, "Sorry, I meant how do you", false, false, 3200);
        c1.corrects = Some(6);
        r.tx.send(Input::Event(c1)).await.unwrap();
        at(&r, 3300).await;
        let cleared = drain(&mut r).await;
        assert_eq!(
            shown(&cards(&cleared))[&1].view.first_line,
            "",
            "the old answer is cleared as soon as the correction starts"
        );
        let mut c2 = ev(
            7,
            "Sorry, I meant how do you approach design reviews",
            false,
            true,
            3400,
        );
        c2.corrects = Some(6);
        r.tx.send(Input::Event(c2)).await.unwrap();
        let mut corr = ev(
            7,
            "Sorry, I meant how do you approach design reviews with product managers",
            true,
            true,
            3500,
        );
        corr.corrects = Some(6);
        r.tx.send(Input::Event(corr)).await.unwrap();
        at(&r, 7000).await;
        let out = drain(&mut r).await;
        let all: Vec<CardUpdate> = cards(&first)
            .into_iter()
            .chain(cards(&cleared))
            .chain(cards(&out))
            .collect();
        let s = shown(&all);
        assert_eq!(s.len(), 1, "exactly one card");
        assert!(
            s[&1].view.first_line.contains("Sorry, I meant how do you"),
            "{:?}",
            s[&1].view.first_line
        );
        let recs: Vec<LatencyRecord> = latency(&first).into_iter().chain(latency(&out)).collect();
        assert_eq!(recs.len(), 2, "each question gets its record");
        assert_ne!(
            recs[0].detail["provider_queued_ms"], recs[1].detail["provider_queued_ms"],
            "the correction is answered by its own request"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn not_a_question_withdraws_an_early_match_and_my_speech_is_ignored() {
        let mut r = rig(500.0);
        prepared(&r.tx, PREP).await;
        at(&r, 500).await;
        r.tx.send(Input::Event(ev(8, "What is your biggest weakness", false, false, 500)))
            .await
            .unwrap();
        at(&r, 700).await;
        let mut not_q = ev(
            8,
            "What is your biggest weakness, said nobody ever, anyway moving on",
            true,
            false,
            1500,
        );
        not_q.is_question = false;
        r.tx.send(Input::Event(not_q)).await.unwrap();
        let mut mine = ev(9, "Why do you want this job", true, true, 2000);
        mine.source = Source::Me;
        r.tx.send(Input::Event(mine)).await.unwrap();
        at(&r, 3000).await;
        let out = drain(&mut r).await;
        let s = shown(&cards(&out));
        assert_eq!(s.len(), 1);
        assert_eq!(s[&1].state, CardState::Withdrawn);
        assert!(latency(&out).is_empty());
    }

    /// The real Responses client (not the simulator) against a local SSE stub,
    /// through the engine: the card shows the streamed answer with its cited
    /// source, and the latency record carries the client's timing.
    #[tokio::test]
    async fn the_real_client_answers_through_the_engine() {
        use crate::docs::{parse_bytes, DocKind};
        use crate::provider::stream::OpenAiStream;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        let deltas = [
            "I moved the ledger ",
            "with dual writes.
",
            "- One flag rolled it back [P].",
        ];
        let mut body = String::new();
        for d in deltas {
            body.push_str(&format!(
                "data: {}

",
                serde_json::json!({"type": "response.output_text.delta", "delta": d})
            ));
        }
        body.push_str("data: {\"type\":\"response.completed\",\"response\":{\"usage\":{\"input_tokens\":900,\"input_tokens_details\":{\"cached_tokens\":0},\"output_tokens\":20}}}

");
        Mock::given(method("POST"))
            .and(path("/v1/responses"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "text/event-stream")
                    .set_body_string(body),
            )
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v1/models"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        let store = Store::memory().unwrap();
        let p = crate::profiles::create(&store, "Alex").unwrap();
        let notes = crate::documents::add(
            &store,
            p.id,
            "Project notes",
            &parse_bytes(
                DocKind::Txt,
                b"The ledger cut-over used dual writes and a single rollback flag.",
            )
            .unwrap(),
        )
        .unwrap();
        let g = Arc::new(Grounding::build(&store, p.id, &[notes.id], "").unwrap());
        let clock = SessionClock::start();
        let client = Arc::new(OpenAiStream::new(&server.uri(), "sk-test".into(), clock).unwrap());
        let (tx, mut rx, _h) = Engine::spawn(
            EngineConfig {
                auto_paint_ms: Some(1.0),
                ..EngineConfig::default()
            },
            ctx(),
            g,
            client,
            clock,
        );
        tx.send(Input::Event(ev(
            1,
            "How did you roll back the ledger cut-over?",
            true,
            true,
            0,
        )))
        .await
        .unwrap();
        let mut last = None;
        let mut rec = None;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while rec.is_none() && tokio::time::Instant::now() < deadline {
            if let Ok(Some(o)) = tokio::time::timeout(Duration::from_millis(200), rx.recv()).await {
                match o {
                    Output::Card(c) => last = Some(c),
                    Output::Latency(l) => rec = Some(l),
                    Output::Request(_) => {}
                }
            }
        }
        let c = last.unwrap();
        assert_eq!(c.view.first_line, "I moved the ledger with dual writes.");
        assert_eq!(c.view.points, vec!["One flag rolled it back."]);
        // One short document is all in the fixed prefix (ABOUT), so it's
        // cited [P], not repeated as a numbered source.
        assert_eq!(c.sources.len(), 1);
        assert_eq!(c.sources[0].mark, "[P]");
        assert_eq!(c.sources[0].name, "Project notes");
        let r = rec.unwrap();
        assert_eq!(r.path, AnswerPath::Fresh);
        assert_eq!(r.detail["provider_input_tokens"], 900.0);
        assert!(r.detail.contains_key("provider_headers_ms") && r.detail.contains_key("provider_first_token_ms"));
        assert!(
            r.detail.contains_key("provider_connect_ms"),
            "a new connection was timed"
        );
    }

    #[test]
    fn similarity_and_technical_split() {
        assert!(
            similarity(
                "How would you design a rate limiter",
                "How would you design a rate limiter?"
            ) > 0.9
        );
        assert!(similarity("How would you design a rate limiter", "Tell me about your weakness") < 0.2);
        assert!(is_technical("How would you design a cache?"));
        assert!(!is_technical("What is your biggest weakness?"));
    }
}
