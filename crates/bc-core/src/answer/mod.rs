//! The answer engine (PLAN §5 `answer`, built in M5): prompts per scenario,
//! prepared answers, early matching, speculative requests with cancellation,
//! streaming to the UI, grounding in the selected documents. M1: the seam only.

pub mod engine;
pub mod format;
pub mod matcher;
pub mod prepare;
pub mod prompts;

use crate::{CoreError, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Path {
    Prepared,
    Speculative,
    Fresh,
}

pub trait AnswerEngine: Send {
    /// Begin answering `question`; text streams out through events (M5).
    fn answer(&mut self, question: &str) -> Result<Path>;
}

pub struct Stub;

impl AnswerEngine for Stub {
    fn answer(&mut self, _: &str) -> Result<Path> {
        Err(CoreError::NotBuilt("answer engine (M5)"))
    }
}
