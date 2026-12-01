//! The typed IPC surface between the UI and the core. Every payload here is
//! exported to TypeScript (`ui/src/ipc/generated/`) by ts-rs when the tests
//! run; `ui/src/ipc/index.ts` maps command and event names to these types.
//! Rule: nothing here ever carries the API key.

use serde::Serialize;
use ts_rs::TS;

pub use bc_core::provider::KeyCheck;
pub use bc_core::secrets::KeyState;

/// Event names (Rust and TS must agree; the TS map repeats them).
pub mod events {
    pub const BAR_STATE: &str = "bar://state";
    pub const TYPING_ENDED: &str = "typing://ended";
    pub const KEY_CHECKED: &str = "key://checked";
}

#[derive(Clone, Debug, Serialize, TS)]
#[ts(export, export_to = "../../ui/src/ipc/generated/")]
pub struct AppInfo {
    pub version: String,
    /// "debug" or "release".
    pub build: String,
    /// The heal schedule in use (see results/M1.md).
    pub heal_schedule: String,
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
