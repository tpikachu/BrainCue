//! The typed IPC surface between the UI and the core. Every payload here is
//! exported to TypeScript (`ui/src/ipc/generated/`) by ts-rs when the tests
//! run; `ui/src/ipc/index.ts` maps command and event names to these types.
//! Rule: nothing here ever carries the API key.

use serde::Serialize;
use ts_rs::TS;

pub use bc_core::answer::engine::CardUpdate;
pub use bc_core::answer::prepare::PrepareProgress;
pub use bc_core::documents::Document;
pub use bc_core::profiles::Profile;
pub use bc_core::provider::KeyCheck;
pub use bc_core::secrets::KeyState;
pub use bc_core::sessions::{SessionKind, SessionSetup, SessionSummary};
pub use bc_core::settings::Settings;

/// Event names (Rust and TS must agree; the TS map repeats them).
pub mod events {
    pub const BAR_STATE: &str = "bar://state";
    pub const TYPING_ENDED: &str = "typing://ended";
    pub const KEY_CHECKED: &str = "key://checked";
    /// A session started: the bar shows it.
    pub const SESSION_STARTED: &str = "session://started";
    /// The session ended (from the bar): the main window returns to Home.
    pub const SESSION_ENDED: &str = "session://ended";
    /// An answer card changed (M5): the bar draws its newest revision.
    pub const ANSWER_CARD: &str = "answer://card";
    /// Prepared-answer progress for the setup sheet ("18 of 30 ready").
    pub const PREPARE_PROGRESS: &str = "prepare://progress";
}

#[derive(Clone, Debug, Serialize, TS)]
#[ts(export, export_to = "../../ui/src/ipc/generated/")]
pub struct AppInfo {
    pub version: String,
    /// "debug" or "release".
    pub build: String,
    /// The heal schedule in use (see results/M1.md).
    pub heal_schedule: String,
    /// "light" or "dark" to force a theme (`BRAINCUE_THEME`, for screenshots);
    /// null follows the system.
    pub theme: Option<String>,
}

/// What the bar is doing, as the OS reports it.
#[derive(Clone, Debug, Serialize, TS)]
#[ts(export, export_to = "../../ui/src/ipc/generated/")]
pub struct BarStatus {
    pub visible: bool,
    /// The OS reports WDA_EXCLUDEFROMCAPTURE on the bar right now.
    pub excluded: bool,
    /// Times the heal loop restored the flag since start.
    pub heals: u32,
    /// The heal loop is running (only while the bar is visible).
    pub healing: bool,
}

#[derive(Clone, Debug, Serialize, TS)]
#[ts(export, export_to = "../../ui/src/ipc/generated/")]
pub struct TypingResult {
    /// Typing mode is on (after begin) / off (after end).
    pub on: bool,
    /// The bar (begin) or the previous window (end) has the focus now.
    pub focus_ok: bool,
    pub ms: f64,
}

#[derive(Clone, Copy, Debug, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../ui/src/ipc/generated/")]
pub enum TypingEnd {
    /// Enter / Esc.
    GaveBack,
    /// The user clicked elsewhere first.
    Deactivated,
}

#[derive(Clone, Debug, Serialize, TS)]
#[ts(export, export_to = "../../ui/src/ipc/generated/")]
pub struct TypingEnded {
    pub by: TypingEnd,
}

/// What the main window needs to decide where to start.
#[derive(Clone, Debug, Serialize, TS)]
#[ts(export, export_to = "../../ui/src/ipc/generated/")]
pub struct Boot {
    /// No profile yet: show first run.
    pub first_run: bool,
    pub profiles: Vec<Profile>,
    #[ts(type = "number | null")]
    pub active_profile: Option<i64>,
    pub key: KeyState,
    /// A session is live (the bar is showing it).
    pub live: Option<LiveSession>,
}

/// First run's outcome. A failed key check saves nothing, so the screen can
/// keep what was typed and say why.
#[derive(Clone, Debug, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export, export_to = "../../ui/src/ipc/generated/")]
pub enum FirstRunResult {
    Done {
        profile: Profile,
        /// The résumé couldn't be added (one sentence); the profile was.
        resume_error: Option<String>,
    },
    KeyFailed {
        check: KeyCheck,
    },
}

/// One file's outcome when adding documents.
#[derive(Clone, Debug, Serialize, TS)]
#[ts(export, export_to = "../../ui/src/ipc/generated/")]
pub struct AddResult {
    pub file: String,
    pub document: Option<Document>,
    /// One plain sentence when the file wasn't added.
    pub error: Option<String>,
}

/// Text from a dropped file (the job description), or why not.
#[derive(Clone, Debug, Serialize, TS)]
#[ts(export, export_to = "../../ui/src/ipc/generated/")]
pub struct TextResult {
    pub text: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize, TS)]
#[ts(export, export_to = "../../ui/src/ipc/generated/")]
pub struct Choice {
    pub id: String,
    pub label: String,
}

/// The lists Settings and the setup sheet offer.
#[derive(Clone, Debug, Serialize, TS)]
#[ts(export, export_to = "../../ui/src/ipc/generated/")]
pub struct Options {
    pub models: Vec<Choice>,
    pub languages: Vec<String>,
    pub coding_languages: Vec<String>,
    /// The eight scenarios with their sheet descriptions (prompt copy, M5).
    pub scenarios: Vec<Choice>,
}

/// The session the bar shows.
#[derive(Clone, Debug, Serialize, TS)]
#[ts(export, export_to = "../../ui/src/ipc/generated/")]
pub struct LiveSession {
    #[ts(type = "number")]
    pub id: i64,
    pub kind: SessionKind,
    pub label: String,
    pub title: String,
    /// Unix seconds.
    #[ts(type = "number")]
    pub started_at: i64,
    /// The one-time shortcut card (first session only).
    pub show_card: bool,
    pub shortcuts: Vec<Choice>,
}

/// Errors cross IPC as plain messages.
#[derive(Debug, thiserror::Error)]
pub enum CmdError {
    #[error("{0}")]
    Core(#[from] bc_core::CoreError),
    #[error("{0}")]
    App(String),
}

impl Serialize for CmdError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

pub type CmdResult<T> = Result<T, CmdError>;
