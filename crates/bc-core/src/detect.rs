//! Question detection (PLAN §5 `detect`, built in M4): on streaming text, is
//! this a question, is it complete, what is it about. Local, with rules as the
//! fallback.
//!
//! [`QuestionEvent`] is the seam between M4 (which produces it) and M5's answer
//! engine (which consumes it). M5 feeds the engine from scripted events until
//! M4 exists.
//!
//! # Contract
//!
//! Detection emits one `QuestionEvent` every time its view of an utterance
//! changes: new words, a changed interim transcript, a changed verdict, or the
//! final transcript.
//!
//! - **Utterances:** one utterance is one stretch of speech from one source.
//!   Its events share an `utterance` id, arrive in order, and each carries the
//!   WHOLE text so far (not a delta).
//! - **Final:** exactly one event per utterance has `is_final = true`, and it is
//!   the last one; an id is never reused. Its `spoken_end_ms` is the end of
//!   speech from voice-activity detection: the moment the PLAN §4 metric
//!   starts from.
//! - **Verdicts:** `is_question`, `complete` and `confidence` may change from
//!   event to event (and back). `complete` means the question's intent is clear
//!   enough to answer, and may be true before the final: that is when the
//!   engine starts a speculative request. Events with `is_question = false`
//!   are still sent; they let the engine withdraw an early match.
//! - **Times:** milliseconds on the session clock (the same clock as
//!   [`crate::stt::Transcript`]: monotonic, 0 at session start).
//!   `spoken_*` come from the audio; `emitted_ms` is when detection produced
//!   the event, so `emitted_ms >= spoken_end_ms`, and the gap is detection's
//!   own delay.
//! - **Corrections:** when a new utterance corrects or continues an earlier
//!   question ("sorry, I mean…", "…and how did you test it"), detection sets
//!   `corrects` to that earlier utterance's id. The engine then replaces that
//!   question's answer in place; it never opens a second card for it.
//! - **Sources:** the engine answers `Them` only. `Me` events tell it the user
//!   is speaking; they never start an answer.

use crate::audio::Source;
use crate::Result;
use serde::{Deserialize, Serialize};

/// One update about one utterance (see the module's contract).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuestionEvent {
    /// Stable for every update of the same utterance; never reused.
    pub utterance: u64,
    /// Who is speaking: the interviewer (`Them`, system audio) or you (`Me`).
    pub source: Source,
    /// The utterance's whole text so far.
    pub text: String,
    /// The transcript of this utterance won't change again (the last event).
    pub is_final: bool,
    /// Detection thinks this utterance is a question.
    pub is_question: bool,
    /// The question's intent is complete enough to answer (may precede the
    /// final).
    pub complete: bool,
    /// Detection's confidence in `is_question`, 0.0–1.0.
    pub confidence: f32,
    /// Session clock: when the first word of the utterance was spoken.
    pub spoken_start_ms: i64,
    /// Session clock: when the last word in `text` ended; on the final, the
    /// end of speech (VAD).
    pub spoken_end_ms: i64,
    /// Session clock: when detection emitted this event.
    pub emitted_ms: i64,
    /// The earlier utterance this one corrects or continues, if any: its
    /// answer is replaced, not joined by a second card.
    #[serde(default)]
    pub corrects: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Detection {
    pub is_question: bool,
    pub complete: bool,
    pub topic: Option<String>,
}

pub trait Detector: Send {
    fn check(&mut self, text_so_far: &str) -> Result<Detection>;
}

/// Not built yet: never claims a question.
pub struct Stub;

impl Detector for Stub {
    fn check(&mut self, _: &str) -> Result<Detection> {
        Ok(Detection {
            is_question: false,
            complete: false,
            topic: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn question_events_round_trip_as_json() {
        let e = QuestionEvent {
            utterance: 7,
            source: Source::Them,
            text: "Tell me about a time you".into(),
            is_final: false,
            is_question: true,
            complete: false,
            confidence: 0.62,
            spoken_start_ms: 12_000,
            spoken_end_ms: 13_400,
            emitted_ms: 13_950,
            corrects: None,
        };
        let j = serde_json::to_string(&e).unwrap();
        assert!(j.contains("\"source\":\"them\""), "{j}");
        assert_eq!(serde_json::from_str::<QuestionEvent>(&j).unwrap(), e);
        // Older fixtures without the field still load.
        let old = j.replace(r#","corrects":null"#, "");
        assert!(!old.contains("corrects"));
        assert_eq!(serde_json::from_str::<QuestionEvent>(&old).unwrap().corrects, None);
    }
}
