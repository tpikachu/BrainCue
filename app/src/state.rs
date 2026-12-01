//! App state shared by commands: the store, the provider client and the bar.

use bc_core::provider::OpenAi;
use bc_core::store::Store;
use bc_stealth::{HealSchedule, Healer};
use std::sync::Mutex;

pub struct AppState {
    pub store: Mutex<Store>,
    pub provider: OpenAi,
    pub bar: Mutex<Option<BarHandle>>,
    pub heal_schedule: HealSchedule,
}

pub struct BarHandle {
    pub hwnd: isize,
    pub healer: Healer,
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
