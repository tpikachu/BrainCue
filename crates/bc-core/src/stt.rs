//! On-device speech-to-text (PLAN §5 `stt`, built in M3): Nemotron streaming
//! via sherpa-onnx, one stream per audio source, interim and final text. The
//! model is chosen by S1/M3's measurements. M1: the seam only.

use crate::audio::Source;
use crate::{CoreError, Result};

#[derive(Clone, Debug, PartialEq)]
pub struct Transcript {
    pub source: Source,
    pub text: String,
    /// Interim text may still change; a final won't.
    pub is_final: bool,
    /// Milliseconds on the session clock.
    pub start_ms: i64,
    pub end_ms: i64,
}

pub trait SpeechToText: Send {
    fn feed(&mut self, source: Source, pcm16_mono_16k: &[i16]) -> Result<Vec<Transcript>>;
}

pub struct Stub;

impl SpeechToText for Stub {
    fn feed(&mut self, _: Source, _: &[i16]) -> Result<Vec<Transcript>> {
        Err(CoreError::NotBuilt("speech-to-text (M3)"))
    }
}
