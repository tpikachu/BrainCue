//! BrainCue core (PLAN §5): one module per concern, no Tauri dependency, so
//! every module is unit-testable on its own.
//!
//! State after M2:
//! - **real:** `store` (SQLite + migrations), `secrets` (DPAPI), `provider`
//!   (the key check against `/v1/models`), `metrics` (records without text),
//!   `profiles`, `documents` + `docs` (PDF/DOCX/TXT parsing with limits),
//!   `sessions` (setup sheets, recent list, prefill), `settings`;
//! - **stubbed:** `audio`, `stt`, `detect`, `answer` — their traits are the
//!   seams later milestones fill (M3 audio/stt, M4 detect, M5 answer). Each
//!   stub says so instead of pretending to work.

pub mod answer;
pub mod audio;
pub mod clock;
pub mod detect;
pub mod docs;
pub mod documents;
pub mod error;
pub mod grounding;
pub mod metrics;
pub mod profiles;
pub mod provider;
pub mod secrets;
pub mod sessions;
pub mod settings;
pub mod store;
pub mod stt;

pub use error::{CoreError, Result};
