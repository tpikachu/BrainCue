//! BrainCue core (PLAN §5): one module per concern, no Tauri dependency, so
//! every module is unit-testable on its own.
//!
//! M1 state:
//! - **real:** `store` (SQLite + migrations), `secrets` (DPAPI), `provider`
//!   (the key check against `/v1/models`), `metrics` (records without text);
//! - **stubbed:** `audio`, `stt`, `detect`, `answer`, `docs` — their traits are
//!   the seams later milestones fill (M3 audio/stt, M4 detect, M5 answer,
//!   M2 docs). Each stub says so instead of pretending to work.

pub mod answer;
pub mod audio;
pub mod detect;
pub mod docs;
pub mod error;
pub mod metrics;
pub mod provider;
pub mod secrets;
pub mod store;
pub mod stt;

pub use error::{CoreError, Result};
