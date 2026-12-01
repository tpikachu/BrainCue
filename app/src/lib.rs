//! BrainCue 3 — the Tauri shell. It owns the windows and the IPC surface; the
//! work lives in `bc-core` (no Tauri dependency) and the bar's stealth in
//! `bc-stealth` (kept separate so it can be replaced or removed on its own).

mod bar;
mod commands;
mod home;
pub mod ipc;
mod live;
pub mod parse;
mod screens;
mod selftest;
mod state;
mod windows;

use bc_core::provider::OpenAi;
use bc_core::store::Store;
use state::AppState;
use std::sync::Mutex;
use tauri::Manager;

pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_env("BRAINCUE_LOG").unwrap_or_else(|_| "info".into()))
        .with_writer(std::io::stderr)
        .try_init();
    let selftest = selftest::parse_args();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::key_state,
            commands::key_save,
            commands::key_clear,
            commands::key_check,
            commands::bar_get,
            commands::bar_show,
            commands::bar_hide,
            commands::typing_begin,
            commands::typing_end,
            commands::region_open,
            commands::region_close,
            home::boot,
            home::options,
            home::first_run,
            home::profile_create,
            home::profile_rename,
            home::profile_delete,
            home::profile_select,
            home::profiles_list,
            home::docs_list,
            home::docs_add,
            home::docs_rename,
            home::docs_remove,
            home::file_text,
            home::sessions_recent,
            home::session_prefill,
            home::session_start,
            home::session_live,
            home::session_end,
            home::card_dismiss,
            home::settings_get,
            home::settings_save,
            home::key_replace,
            home::prepare_start,
            home::prepare_stop,
            home::ask,
            home::answer_painted,
            home::bar_set_height,
        ])
        .setup(move |app| {
            let data = state::data_dir(app.handle())?;
            std::fs::create_dir_all(&data)?;
            let store = Store::open(&data.join("braincue.db")).map_err(|e| e.to_string())?;
            let provider = OpenAi::from_env().map_err(|e| e.to_string())?;
            tracing::info!(provider = provider.base(), "provider");
            app.manage(AppState {
                store: Mutex::new(store),
                provider,
                bar: Mutex::new(None),
                heal_schedule: state::heal_schedule(),
                live: Mutex::new(None),
                engine: Mutex::new(None),
                prepare: Mutex::new(None),
            });

            let handle = app.handle().clone();
            if let Some(t) = selftest.clone() {
                // Self-test: the bar (and, for typing, the main window); then check.
                if matches!(
                    t,
                    selftest::SelfTest::Typing { .. } | selftest::SelfTest::Screens { .. }
                ) {
                    windows::create_main(&handle)?;
                }
                windows::create_bar(&handle)?;
                std::thread::spawn(move || selftest::run(handle, t));
                return Ok(());
            }
            windows::create_main(&handle)?;
            windows::create_bar(&handle)?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("BrainCue failed to start");
}
