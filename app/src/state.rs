//! App state shared by commands: the store, the provider client, the bar and
//! the live session.

use bc_core::provider::OpenAi;
use bc_core::store::Store;
use bc_stealth::{HealSchedule, Healer};
use std::sync::Mutex;

pub struct AppState {
    pub store: Mutex<Store>,
    pub provider: OpenAi,
    pub bar: Mutex<Option<BarHandle>>,
    pub heal_schedule: HealSchedule,
    /// The session the bar is showing, if any.
    pub live: Mutex<Option<crate::ipc::LiveSession>>,
    /// The live session's answer engine (M5).
    pub engine: Mutex<Option<crate::live::LiveEngine>>,
    /// Prepared-answer generation for the open sheet or the live session.
    pub prepare: Mutex<Option<crate::live::PrepareJob>>,
}

pub struct BarHandle {
    pub hwnd: isize,
    /// Running only while the bar is visible (PM decision 17): started before
    /// a show, stopped after a hide.
    pub healer: Option<Healer>,
    /// Heals done by loops that have since stopped.
    pub past_heals: u64,
}

impl BarHandle {
    pub fn heals(&self) -> u64 {
        self.past_heals
            + self
                .healer
                .as_ref()
                .map(|h| h.heals.load(std::sync::atomic::Ordering::Relaxed))
                .unwrap_or(0)
    }
}

/// The heal schedule: `BRAINCUE_HEAL_SCHEDULE` (timer-period | sleep |
/// high-res | high-res-<N>ms) for measurement, else the default chosen in M1
/// (results/M1.md).
pub fn heal_schedule() -> HealSchedule {
    std::env::var("BRAINCUE_HEAL_SCHEDULE")
        .ok()
        .and_then(|s| HealSchedule::parse(&s))
        .unwrap_or(DEFAULT_SCHEDULE)
}

pub const DEFAULT_SCHEDULE: HealSchedule = HealSchedule::TimerPeriod;

/// Where the app keeps its data: `%LOCALAPPDATA%\com.braincue.v3`, or
/// `BRAINCUE_DATA_DIR` (tests use a throwaway folder, never the real one).
pub fn data_dir(app: &tauri::AppHandle) -> tauri::Result<std::path::PathBuf> {
    use tauri::Manager;
    match std::env::var_os("BRAINCUE_DATA_DIR") {
        Some(d) => Ok(std::path::PathBuf::from(d)),
        None => app.path().app_local_data_dir(),
    }
}

/// UI keys in the settings table that aren't user settings.
pub mod keys {
    pub const ACTIVE_PROFILE: &str = "ui.active_profile";
    pub const CARD_SEEN: &str = "ui.shortcut_card_seen";
}
