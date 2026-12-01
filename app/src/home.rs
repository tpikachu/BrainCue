//! Commands for first run, Home, the setup sheet, sessions and Settings (M2).
//! The work is in `bc-core`; these wire it to the windows. None returns the
//! API key or a document's text.

use crate::ipc::{
    events, AddResult, Boot, Choice, CmdError, CmdResult, Document, FirstRunResult, KeyCheck, LiveSession, Options,
    Profile, SessionKind, SessionSetup, SessionSummary, Settings, TextResult,
};
use crate::parse::parse_isolated;
use crate::state::{keys, AppState};
use crate::windows::MAIN;
use bc_core::docs::TIME_LIMIT;
use bc_core::{documents, profiles, secrets, sessions, settings};
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager, State};

pub const CODING_LANGUAGES: &[&str] = &[
    "Python",
    "Java",
    "JavaScript",
    "TypeScript",
    "C++",
    "C#",
    "Go",
    "Rust",
    "Kotlin",
    "Swift",
    "SQL",
];

fn active_profile(state: &AppState) -> CmdResult<Option<i64>> {
    let store = state.store.lock().unwrap();
    let stored = store
        .get_setting(keys::ACTIVE_PROFILE)?
        .and_then(|v| v.parse::<i64>().ok());
    let list = profiles::list(&store)?;
    Ok(match stored {
        Some(id) if list.iter().any(|p| p.id == id) => Some(id),
        _ => list.first().map(|p| p.id),
    })
}

#[tauri::command]
pub fn boot(state: State<'_, AppState>) -> CmdResult<Boot> {
    let active = active_profile(&state)?;
    let store = state.store.lock().unwrap();
    let profiles = profiles::list(&store)?;
    Ok(Boot {
        first_run: profiles.is_empty(),
        profiles,
        active_profile: active,
        key: secrets::key_state(&store)?,
        live: state.live.lock().unwrap().clone(),
    })
}

#[tauri::command]
pub fn options() -> Options {
    Options {
        models: settings::ANSWER_MODELS
            .iter()
            .map(|(id, label)| Choice {
                id: id.to_string(),
                label: label.to_string(),
            })
            .collect(),
        languages: settings::LANGUAGES.iter().map(|s| s.to_string()).collect(),
        coding_languages: CODING_LANGUAGES.iter().map(|s| s.to_string()).collect(),
    }
}

// ---- first run -------------------------------------------------------------------

/// Name, key and an optional résumé, on one screen. The key is checked first;
/// if the check fails nothing is saved. `skip_check` is the "Continue anyway"
/// after an unreachable provider (offline): the key is saved unchecked.
#[tauri::command]
pub async fn first_run(
    state: State<'_, AppState>,
    name: String,
    key: String,
    resume: Option<String>,
    skip_check: bool,
) -> CmdResult<FirstRunResult> {
    let name = profiles::clean_name(&name)?;
    let key = key.trim().to_string();
    if key.is_empty() {
        return Err(CmdError::App("Enter your OpenAI API key.".into()));
    }
    if !skip_check {
        match state.provider.check_key(&key).await {
            KeyCheck::Valid { .. } => {}
            other => return Ok(FirstRunResult::KeyFailed { check: other }),
        }
    }
    let parsed = match resume.as_deref() {
        Some(p) => Some(parse_off_thread(PathBuf::from(p)).await),
        None => None,
    };
    let store = state.store.lock().unwrap();
    secrets::save_api_key(&store, &key)?;
    let profile = profiles::create(&store, &name)?;
    store.set_setting(keys::ACTIVE_PROFILE, &profile.id.to_string())?;
    let mut resume_error = None;
    if let (Some(path), Some(res)) = (resume.as_deref(), parsed) {
        let file = file_name(path);
        match res {
            Ok(p) => {
                let d = documents::add(&store, profile.id, &documents::display_name(&file), &p)?;
                profiles::set_resume(&store, profile.id, Some(d.id))?;
            }
            Err(e) => resume_error = Some(e.message(&file)),
        }
    }
    Ok(FirstRunResult::Done {
        profile: profiles::get(&store, profile.id)?,
        resume_error,
    })
}

// ---- profiles ----------------------------------------------------------------------

#[tauri::command]
pub fn profile_create(state: State<'_, AppState>, name: String) -> CmdResult<Profile> {
    let store = state.store.lock().unwrap();
    let p = profiles::create(&store, &name)?;
    store.set_setting(keys::ACTIVE_PROFILE, &p.id.to_string())?;
    Ok(p)
}

#[tauri::command]
pub fn profile_rename(state: State<'_, AppState>, id: i64, name: String) -> CmdResult<Profile> {
    Ok(profiles::rename(&state.store.lock().unwrap(), id, &name)?)
}

/// Deletes the profile, its documents and its sessions. The last profile
/// can't be deleted (Home needs one).
#[tauri::command]
pub fn profile_delete(state: State<'_, AppState>, id: i64) -> CmdResult<Vec<Profile>> {
    let store = state.store.lock().unwrap();
    if profiles::list(&store)?.len() <= 1 {
        return Err(CmdError::App(
            "This is the only profile. Create another one before deleting it.".into(),
        ));
    }
    profiles::delete(&store, id)?;
    Ok(profiles::list(&store)?)
}

#[tauri::command]
pub fn profile_select(state: State<'_, AppState>, id: i64) -> CmdResult<Profile> {
    let store = state.store.lock().unwrap();
    let p = profiles::get(&store, id)?;
    store.set_setting(keys::ACTIVE_PROFILE, &id.to_string())?;
    Ok(p)
}

#[tauri::command]
pub fn profiles_list(state: State<'_, AppState>) -> CmdResult<Vec<Profile>> {
    Ok(profiles::list(&state.store.lock().unwrap())?)
}

// ---- documents -----------------------------------------------------------------------

fn file_name(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(path)
        .to_string()
}

async fn parse_off_thread(path: PathBuf) -> Result<bc_core::docs::Parsed, bc_core::docs::DocError> {
    tauri::async_runtime::spawn_blocking(move || parse_isolated(&path, TIME_LIMIT))
        .await
        .unwrap_or(Err(bc_core::docs::DocError::Unreadable))
}

#[tauri::command]
pub fn docs_list(state: State<'_, AppState>, profile_id: i64) -> CmdResult<Vec<Document>> {
    Ok(documents::list(&state.store.lock().unwrap(), profile_id)?)
}

/// Parse and add files (drop or browse). Each file gets its own result; one
/// bad file never stops the rest.
#[tauri::command]
pub async fn docs_add(state: State<'_, AppState>, profile_id: i64, paths: Vec<String>) -> CmdResult<Vec<AddResult>> {
    {
        let store = state.store.lock().unwrap();
        profiles::get(&store, profile_id)?;
    }
    let mut out = Vec::new();
    for path in paths {
        let file = file_name(&path);
        let parsed = parse_off_thread(PathBuf::from(&path)).await;
        let r = match parsed {
            Ok(p) => {
                let store = state.store.lock().unwrap();
                match documents::add(&store, profile_id, &documents::display_name(&file), &p) {
                    Ok(d) => AddResult {
                        file,
                        document: Some(d),
                        error: None,
                    },
                    Err(e) => AddResult {
                        file,
                        document: None,
                        error: Some(e.to_string()),
                    },
                }
            }
            Err(e) => AddResult {
                error: Some(e.message(&file)),
                file,
                document: None,
            },
        };
        out.push(r);
    }
    Ok(out)
}

#[tauri::command]
pub fn docs_rename(state: State<'_, AppState>, id: i64, name: String) -> CmdResult<Document> {
    Ok(documents::rename(&state.store.lock().unwrap(), id, &name)?)
}

#[tauri::command]
pub fn docs_remove(state: State<'_, AppState>, id: i64) -> CmdResult<()> {
    Ok(documents::remove(&state.store.lock().unwrap(), id)?)
}

/// A dropped job description: the file's text, capped to the field's limit.
#[tauri::command]
pub async fn file_text(path: String) -> TextResult {
    let file = file_name(&path);
    match parse_off_thread(PathBuf::from(&path)).await {
        Ok(p) => TextResult {
            text: Some(p.text.chars().take(sessions::MAX_JD).collect()),
            error: None,
        },
        Err(e) => TextResult {
            text: None,
            error: Some(e.message(&file)),
        },
    }
}

// ---- sessions --------------------------------------------------------------------------

#[tauri::command]
pub fn sessions_recent(state: State<'_, AppState>, profile_id: i64) -> CmdResult<Vec<SessionSummary>> {
    Ok(sessions::recent(&state.store.lock().unwrap(), profile_id, 5)?)
}

#[tauri::command]
pub fn session_prefill(
    state: State<'_, AppState>,
    profile_id: i64,
    kind: SessionKind,
) -> CmdResult<Option<SessionSetup>> {
    Ok(sessions::prefill(&state.store.lock().unwrap(), profile_id, kind)?)
}

fn live_for(state: &AppState, s: &SessionSummary) -> CmdResult<LiveSession> {
    let store = state.store.lock().unwrap();
    let seen = store.get_setting(keys::CARD_SEEN)?.is_some();
    let sc = settings::load(&store)?.shortcuts;
    Ok(LiveSession {
        id: s.id,
        kind: s.kind,
        label: s.label.clone(),
        title: s.title.clone(),
        started_at: s.started_at,
        show_card: !seen,
        shortcuts: vec![
            Choice {
                id: sc.screenshot,
                label: "Screenshot an area, for a coding question or a diagram".into(),
            },
            Choice {
                id: sc.toggle_bar,
                label: "Hide or show BrainCue".into(),
            },
            Choice {
                id: sc.answer_now,
                label: "Answer what was just said, now".into(),
            },
        ],
    })
}

/// Start: store the session with its setup, then show the bar in its idle
/// state. Audio (M3) and prepared answers (M5) attach here later.
#[tauri::command]
pub fn session_start(
    app: AppHandle,
    state: State<'_, AppState>,
    profile_id: i64,
    setup: SessionSetup,
) -> CmdResult<LiveSession> {
    if state.live.lock().unwrap().is_some() {
        return Err(CmdError::App("A session is already running. End it first.".into()));
    }
    let summary = sessions::start(&state.store.lock().unwrap(), profile_id, setup)?;
    let live = live_for(&state, &summary)?;
    *state.live.lock().unwrap() = Some(live.clone());
    let h = if live.show_card {
        crate::bar::HEIGHT_WITH_CARD
    } else {
        crate::bar::HEIGHT
    };
    crate::bar::place(&app, h);
    let _ = app.emit(events::SESSION_STARTED, live.clone());
    crate::bar::show(&app);
    Ok(live)
}

/// The live session, for the bar when it loads.
#[tauri::command]
pub fn session_live(state: State<'_, AppState>) -> Option<LiveSession> {
    state.live.lock().unwrap().clone()
}

/// End session (from the bar, for now): hide the bar, close the record, and
/// bring the main window back to Home.
#[tauri::command]
pub fn session_end(app: AppHandle, state: State<'_, AppState>) -> CmdResult<Option<SessionSummary>> {
    let live = state.live.lock().unwrap().take();
    crate::bar::hide(&app);
    let ended = match live {
        Some(l) => Some(sessions::end(&state.store.lock().unwrap(), l.id)?),
        None => None,
    };
    let _ = app.emit(events::SESSION_ENDED, ended.clone());
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
    Ok(ended)
}

/// "Got it" on the one-time shortcut card.
#[tauri::command]
pub fn card_dismiss(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    state.store.lock().unwrap().set_setting(keys::CARD_SEEN, "1")?;
    if let Some(l) = state.live.lock().unwrap().as_mut() {
        l.show_card = false;
    }
    crate::bar::place(&app, crate::bar::HEIGHT);
    Ok(())
}

// ---- settings --------------------------------------------------------------------------

#[tauri::command]
pub fn settings_get(state: State<'_, AppState>) -> CmdResult<Settings> {
    Ok(settings::load(&state.store.lock().unwrap())?)
}

/// Validate and store; returns what was stored (shortcuts normalized).
#[tauri::command]
pub fn settings_save(state: State<'_, AppState>, settings: Settings) -> CmdResult<Settings> {
    Ok(settings::save(&state.store.lock().unwrap(), settings)?)
}

/// Replace the key: check the new one first; store it only if it works.
#[tauri::command]
pub async fn key_replace(state: State<'_, AppState>, key: String) -> CmdResult<KeyCheck> {
    let key = key.trim().to_string();
    if key.is_empty() {
        return Err(CmdError::App("Enter your OpenAI API key.".into()));
    }
    let check = state.provider.check_key(&key).await;
    if matches!(check, KeyCheck::Valid { .. }) {
        secrets::save_api_key(&state.store.lock().unwrap(), &key)?;
    }
    Ok(check)
}
