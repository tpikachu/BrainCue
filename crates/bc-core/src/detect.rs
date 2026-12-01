//! Question detection (PLAN §5 `detect`, built in M4): on streaming text, is
//! this a question, is it complete, what is it about. Local, with rules as the
//! fallback. M1: the seam only.

use crate::Result;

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
