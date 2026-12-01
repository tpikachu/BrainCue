//! Audio capture (PLAN §5 `audio`, built in M3): WASAPI loopback (the other
//! side) and the microphone (you), level meters, voice-activity detection.
//! M1: the seam only.

use crate::{CoreError, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// System audio (loopback): the interviewer.
    Them,
    /// The microphone: you.
    Me,
}

pub trait AudioCapture: Send {
    /// Start capturing `source`; frames go to the speech stream (M3).
    fn start(&mut self, source: Source) -> Result<()>;
    fn stop(&mut self, source: Source) -> Result<()>;
    /// The latest level, 0.0–1.0, for the setup sheet's meters.
    fn level(&self, source: Source) -> f32;
}

/// Not built yet: says so rather than pretending.
pub struct Stub;

impl AudioCapture for Stub {
    fn start(&mut self, _: Source) -> Result<()> {
        Err(CoreError::NotBuilt("audio capture (M3)"))
    }
    fn stop(&mut self, _: Source) -> Result<()> {
        Ok(())
    }
    fn level(&self, _: Source) -> f32 {
        0.0
    }
}
