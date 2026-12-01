//! Commands the UI can invoke. Each returns a typed result (`ipc.rs`); none
//! ever returns the API key.

use crate::ipc::{
    events, AppInfo, BarStatus, CmdError, CmdResult, KeyCheck, KeyState, TypingEnd, TypingEnded, TypingResult,
};
use crate::state::AppState;
use crate::windows::{create_region, BAR, REGION};
use bc_core::secrets;
use tauri::{AppHandle, Emitter, Manager, State};

#[tauri::command]
pub fn app_info(app: AppHandle, state: State<'_, AppState>) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        build: if cfg!(debug_assertions) {
            "debug".into()
        } else {
            "release".into()
        },
        heal_schedule: state.heal_schedule.name(),
    }
}

// ---- the API key -------------------------------------------------------------

#[tauri::command]
pub fn key_state(state: State<'_, AppState>) -> CmdResult<KeyState> {
    Ok(secrets::key_state(&state.store.lock().unwrap())?)
}

/// Store the key (DPAPI-encrypted). Returns only the new state.
#[tauri::command]
pub fn key_save(state: State<'_, AppState>, key: String) -> CmdResult<KeyState> {
    let store = state.store.lock().unwrap();
    secrets::save_api_key(&store, &key)?;
    Ok(secrets::key_state(&store)?)
}

#[tauri::command]
pub fn key_clear(state: State<'_, AppState>) -> CmdResult<KeyState> {
    let store = state.store.lock().unwrap();
    secrets::clear_api_key(&store)?;
    Ok(secrets::key_state(&store)?)
}

/// Check the stored key with the free models call.
#[tauri::command]
pub async fn key_check(app: AppHandle, state: State<'_, AppState>) -> CmdResult<KeyCheck> {
    let key = {
        let store = state.store.lock().unwrap();
        secrets::api_key(&store)?
    };
    let Some(key) = key else {
        return Err(CmdError::App("no key stored".into()));
    };
    let result = state.provider.check_key(&key).await;
    let _ = app.emit(events::KEY_CHECKED, result.clone());
    Ok(result)
}

// ---- the live bar --------------------------------------------------------------

fn bar_status(app: &AppHandle, state: &AppState) -> BarStatus {
    let visible = app
        .get_webview_window(BAR)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    let guard = state.bar.lock().unwrap();
    let (excluded, heals) = match guard.as_ref() {
        Some(b) => (
            bc_stealth::affinity(b.hwnd) == Some(bc_stealth::EXCLUDE),
            b.healer.heals.load(std::sync::atomic::Ordering::Relaxed) as u32,
        ),
        None => (false, 0),
    };
    BarStatus {
        visible,
        excluded,
        heals,
    }
}

#[tauri::command]
pub fn bar_get(app: AppHandle, state: State<'_, AppState>) -> BarStatus {
    bar_status(&app, &state)
}

/// Show the bar without taking the focus (exclusion re-checked first).
#[tauri::command]
pub fn bar_show(app: AppHandle, state: State<'_, AppState>) -> BarStatus {
    if let Some(b) = state.bar.lock().unwrap().as_ref() {
        bc_stealth::show(b.hwnd);
    }
    let s = bar_status(&app, &state);
    let _ = app.emit(events::BAR_STATE, s.clone());
    s
}

#[tauri::command]
pub fn bar_hide(app: AppHandle, state: State<'_, AppState>) -> BarStatus {
    if let Some(b) = state.bar.lock().unwrap().as_ref() {
        bc_stealth::hide(b.hwnd);
    }
    let s = bar_status(&app, &state);
    let _ = app.emit(events::BAR_STATE, s.clone());
    s
}

/// Typing mode on: take the focus on purpose (the user clicked Ask).
#[tauri::command]
pub fn typing_begin(state: State<'_, AppState>) -> TypingResult {
    let Some(raw) = state.bar.lock().unwrap().as_ref().map(|b| b.hwnd) else {
        return TypingResult {
            on: false,
            focus_ok: false,
            ms: 0.0,
        };
    };
    let o = bc_stealth::typing::begin(raw);
    TypingResult {
        on: o.ok || o.foreground_ok,
        focus_ok: o.foreground_ok,
        ms: o.ms,
    }
}

/// Typing mode off (Enter / Esc): focus back to the exact previous window.
#[tauri::command]
pub fn typing_end(app: AppHandle, state: State<'_, AppState>) -> TypingResult {
    let Some(raw) = state.bar.lock().unwrap().as_ref().map(|b| b.hwnd) else {
        return TypingResult {
            on: false,
            focus_ok: false,
            ms: 0.0,
        };
    };
    let o = bc_stealth::typing::end(raw);
    if o.ok {
        let _ = app.emit(
            events::TYPING_ENDED,
            TypingEnded {
                by: TypingEnd::GaveBack,
            },
        );
    }
    TypingResult {
        on: false,
        focus_ok: o.foreground_ok,
        ms: o.ms,
    }
}

// ---- the region selector (M6) ------------------------------------------------------

#[tauri::command]
pub fn region_open(app: AppHandle) -> CmdResult<()> {
    let win = match app.get_webview_window(REGION) {
        Some(w) => w,
        None => create_region(&app).map_err(|e| CmdError::App(e.to_string()))?,
    };
    win.show().map_err(|e| CmdError::App(e.to_string()))?;
    Ok(())
}

#[tauri::command]
pub fn region_close(app: AppHandle) -> CmdResult<()> {
    if let Some(w) = app.get_webview_window(REGION) {
        w.hide().map_err(|e| CmdError::App(e.to_string()))?;
    }
    Ok(())
}
