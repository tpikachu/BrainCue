//! `braincue --self-test-screens OUT_DIR` — screenshots of every M2 screen for
//! results/M2.md, taken with WebView2's own CapturePreview: the page's
//! rendering, not a screen grab, so the capture-excluded bar can be shot too
//! without weakening its protection. Theme from `BRAINCUE_THEME`. The data is a
//! throwaway store (BRAINCUE_DATA_DIR) seeded with a made-up profile.

use crate::state::{keys, AppState};
use crate::windows::{BAR, MAIN};
use bc_core::docs::{DocKind, Parsed};
use bc_core::sessions::{Scenario, SessionSetup, SetupMode};
use bc_core::{documents, profiles, sessions};
use std::path::Path;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

fn wait(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// The page's rendering as PNG bytes.
#[cfg(windows)]
fn capture(win: &WebviewWindow) -> Option<Vec<u8>> {
    use webview2_com::CapturePreviewCompletedHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG;
    use windows::Win32::System::Com::{STREAM_SEEK_END, STREAM_SEEK_SET};
    use windows::Win32::UI::Shell::SHCreateMemStream;
    let (tx, rx) = std::sync::mpsc::channel::<Option<Vec<u8>>>();
    let ok = win.with_webview(move |w| unsafe {
        let fail = tx.clone();
        let run = || -> Option<()> {
            let core = w.controller().CoreWebView2().ok()?;
            let stream = SHCreateMemStream(None)?;
            let s2 = stream.clone();
            let done = tx.clone();
            let handler = CapturePreviewCompletedHandler::create(Box::new(move |hr| {
                let bytes = (|| -> Option<Vec<u8>> {
                    hr.ok()?;
                    let mut end = 0u64;
                    s2.Seek(0, STREAM_SEEK_END, Some(&mut end)).ok()?;
                    s2.Seek(0, STREAM_SEEK_SET, None).ok()?;
                    let mut buf = vec![0u8; end as usize];
                    let mut read = 0u32;
                    s2.Read(buf.as_mut_ptr().cast(), buf.len() as u32, Some(&mut read))
                        .ok()
                        .ok()?;
                    buf.truncate(read as usize);
                    Some(buf)
                })();
                let _ = done.send(bytes);
                Ok(())
            }));
            core.CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, &stream, &handler)
                .ok()?;
            Some(())
        };
        if run().is_none() {
            let _ = fail.send(None);
        }
    });
    if ok.is_err() {
        return None;
    }
    rx.recv_timeout(Duration::from_secs(10)).ok().flatten()
}

#[cfg(not(windows))]
fn capture(_: &WebviewWindow) -> Option<Vec<u8>> {
    None
}

fn shot(win: &WebviewWindow, dir: &Path, theme: &str, name: &str, log: &mut Vec<serde_json::Value>) {
    let file = dir.join(format!("{theme}-{name}.png"));
    let bytes = capture(win);
    let ok = bytes
        .as_ref()
        .map(|b| std::fs::write(&file, b).is_ok())
        .unwrap_or(false);
    log.push(serde_json::json!({ "screen": name, "file": file, "ok": ok, "bytes": bytes.map(|b| b.len()) }));
}

fn go(win: &WebviewWindow, hash: &str, settle_ms: u64) {
    let _ = win.eval(format!("location.hash = '{hash}'; location.reload();"));
    wait(settle_ms);
}

fn parsed(kind: DocKind, text: &str) -> Parsed {
    Parsed {
        kind,
        text: text.into(),
        bytes: text.len() as u64 * 3,
        chars: text.chars().count() as u32,
        truncated: false,
    }
}

/// A made-up profile like the design's: three documents and two sessions.
fn seed(app: &AppHandle) -> bc_core::Result<i64> {
    let state = app.state::<AppState>();
    let store = state.store.lock().unwrap();
    let alex = profiles::create(&store, "Alex Morgan")?;
    let cv = documents::add(
        &store,
        alex.id,
        "Alex Morgan — résumé 2026",
        &parsed(DocKind::Pdf, "Alex Morgan. Backend engineer."),
    )?;
    let short = documents::add(
        &store,
        alex.id,
        "Backend résumé (short)",
        &parsed(DocKind::Docx, "Go, Postgres, payments."),
    )?;
    let notes = documents::add(
        &store,
        alex.id,
        "Project notes — payments migration",
        &parsed(DocKind::Txt, "Ledger migration notes."),
    )?;
    profiles::set_resume(&store, alex.id, Some(cv.id))?;
    let work = profiles::create(&store, "Work meetings")?;
    documents::add(&store, work.id, "Team charter", &parsed(DocKind::Txt, "Charter."))?;
    let n = sessions::start(
        &store,
        alex.id,
        SessionSetup::Interview {
            mode: SetupMode::Quick,
            scenario: Scenario::SoftwareEngineering,
            custom_prompt: String::new(),
            company: "Northwind".into(),
            position: "Platform Engineer".into(),
            job_description: String::new(),
            documents: vec![cv.id],
        },
    )?;
    sessions::end(&store, n.id)?;
    let a = sessions::start(
        &store,
        alex.id,
        SessionSetup::Interview {
            mode: SetupMode::Quick,
            scenario: Scenario::SoftwareEngineering,
            custom_prompt: String::new(),
            company: "Acme".into(),
            position: "Backend Engineer".into(),
            job_description:
                "We're hiring a Backend Engineer to own our payments platform: Go and Postgres services \
                              at 40k requests per second, on-call for the ledger, and close work with the product team."
                    .into(),
            documents: vec![short.id, notes.id],
        },
    )?;
    sessions::end(&store, a.id)?;
    store.set_setting(keys::ACTIVE_PROFILE, &alex.id.to_string())?;
    // A made-up key (throwaway store) so Settings shows its stored-key state.
    bc_core::secrets::save_api_key(&store, "sk-screenshot-fixture-not-a-key")?;
    Ok(alex.id)
}

pub fn run(app: &AppHandle, dir: &Path) -> serde_json::Value {
    let theme = std::env::var("BRAINCUE_THEME").unwrap_or_else(|_| "system".into());
    let _ = std::fs::create_dir_all(dir);
    let Some(main) = app.get_webview_window(MAIN) else {
        return serde_json::json!({ "error": "no main window" });
    };
    let mut log = Vec::new();
    wait(3000);
    shot(&main, dir, &theme, "1-first-run", &mut log);
    let profile = match seed(app) {
        Ok(p) => p,
        Err(e) => return serde_json::json!({ "error": e.to_string() }),
    };
    go(&main, "#/home", 2500);
    shot(&main, dir, &theme, "2-home", &mut log);
    let _ = main.eval("document.getElementById('type').click()");
    wait(600);
    shot(&main, dir, &theme, "2-home-picker", &mut log);
    for (kind, name) in [
        ("interview", "3-setup-interview"),
        ("meeting", "3-setup-meeting"),
        ("coding", "3-setup-coding"),
        ("assessment", "3-setup-assessment"),
    ] {
        go(&main, &format!("#/setup/{kind}"), 2000);
        shot(&main, dir, &theme, name, &mut log);
    }
    go(&main, "#/settings", 2000);
    shot(&main, dir, &theme, "4-settings", &mut log);
    let _ =
        main.eval("[...document.querySelectorAll('button')].find(b => b.textContent === 'Edit shortcuts')?.click()");
    wait(400);
    let _ = main.eval("document.querySelector('.app > div').scrollTop = 100000");
    wait(400);
    shot(&main, dir, &theme, "4-settings-shortcuts", &mut log);

    // The live bar in its idle state, with the one-time shortcut card.
    let state = app.state::<AppState>();
    let started = {
        let store = state.store.lock().unwrap();
        sessions::prefill(&store, profile, sessions::SessionKind::Interview)
            .ok()
            .flatten()
            .and_then(|s| sessions::start(&store, profile, s).ok())
    };
    if let (Some(s), Some(bar)) = (started, app.get_webview_window(BAR)) {
        let live = crate::ipc::LiveSession {
            id: s.id,
            kind: s.kind,
            label: s.label.clone(),
            title: s.title.clone(),
            started_at: s.started_at - 42,
            show_card: true,
            shortcuts: vec![
                crate::ipc::Choice {
                    id: "Ctrl+Shift+U".into(),
                    label: "Screenshot an area, for a coding question or a diagram".into(),
                },
                crate::ipc::Choice {
                    id: "Ctrl+Shift+H".into(),
                    label: "Hide or show BrainCue".into(),
                },
                crate::ipc::Choice {
                    id: "Ctrl+Enter".into(),
                    label: "Answer what was just said, now".into(),
                },
            ],
        };
        *state.live.lock().unwrap() = Some(live.clone());
        crate::bar::place(app, crate::bar::HEIGHT_WITH_CARD);
        let _ = bar.eval("location.reload()");
        crate::bar::show(app);
        let _ = app.emit(crate::ipc::events::SESSION_STARTED, live);
        wait(2500);
        shot(&bar, dir, &theme, "5-bar-idle", &mut log);
        go(&main, "#/home", 2000);
        shot(&main, dir, &theme, "2-home-session-running", &mut log);
        crate::bar::hide(app);
    }
    serde_json::json!({ "theme": theme, "shots": log })
}
