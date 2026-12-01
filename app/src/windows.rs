//! The three windows (PLAN §5): main (normal), live bar (stealth), region
//! selector (M6). Windows are created in code so the bar can be made stealthy
//! before it is ever shown.

use crate::ipc::{events, TypingEnd, TypingEnded};
use crate::state::{AppState, BarHandle};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const MAIN: &str = "main";
pub const BAR: &str = "bar";
pub const REGION: &str = "region";

/// The monitor test runs use: the second one when there is one (screen 1
/// belongs to the user). `BRAINCUE_TEST_SCREEN2=1`.
pub fn test_monitor(app: &AppHandle) -> Option<tauri::Monitor> {
    if std::env::var("BRAINCUE_TEST_SCREEN2").ok().as_deref() != Some("1") {
        return None;
    }
    let monitors = app.available_monitors().ok()?;
    let primary = app.primary_monitor().ok().flatten();
    monitors
        .into_iter()
        .find(|m| Some(m.position()) != primary.as_ref().map(|p| p.position()))
}

/// Where test runs put the main window: near the top left of the test monitor.
fn test_origin(app: &AppHandle) -> Option<(f64, f64)> {
    let other = test_monitor(app)?;
    let p = other.position();
    let scale = other.scale_factor();
    Some((p.x as f64 / scale + 40.0, p.y as f64 / scale + 40.0))
}

pub fn create_main(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    // Main and region share one WebView2 folder; the bar has its own.
    let data = crate::state::data_dir(app)?.join("webview-main");
    let mut b = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::App("main.html".into()))
        .data_directory(data)
        .title("BrainCue")
        .inner_size(1200.0, 760.0)
        .min_inner_size(900.0, 600.0);
    if let Some((x, y)) = test_origin(app) {
        b = b.position(x, y);
    }
    b.build()
}

/// The live bar: hidden until made stealthy, its own WebView2 data folder
/// (its own browser process — decision 15), no taskbar, never activated by
/// accident, capture-excluded before the first show. The heal loop runs while
/// it is visible (`bar.rs`).
pub fn create_bar(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let data = crate::state::data_dir(app)?.join("webview-bar");
    let (x, y) = test_origin(app)
        .map(|(x, y)| (x + 200.0, y + 20.0))
        .unwrap_or((560.0, 12.0));
    let win = WebviewWindowBuilder::new(app, BAR, WebviewUrl::App("bar.html".into()))
        .title("BrainCue bar")
        .data_directory(data)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .shadow(false)
        .resizable(false)
        .visible(false)
        .inner_size(crate::bar::WIDTH, crate::bar::HEIGHT)
        .position(x, y)
        .disable_drag_drop_handler()
        .build()?;
    #[cfg(windows)]
    {
        let raw = win.hwnd()?.0 as isize;
        let excluded = bc_stealth::prepare_bar(raw);
        tracing::info!(excluded, "bar prepared (hidden)");
        let state = app.state::<AppState>();
        *state.bar.lock().unwrap() = Some(BarHandle {
            hwnd: raw,
            healer: None,
            past_heals: 0,
        });
        // Typing mode ends if the user goes elsewhere: blur the page, tell the UI.
        let w2 = win.clone();
        bc_stealth::typing::install(raw, move |_| {
            let _ = w2.eval("document.activeElement && document.activeElement.blur()");
            let _ = w2.emit(
                events::TYPING_ENDED,
                TypingEnded {
                    by: TypingEnd::Deactivated,
                },
            );
        });
        // No default context menu in the bar (decision 14), at the WebView2 level
        // too (the page also blocks it).
        let _ = win.with_webview(|w| unsafe {
            if let Ok(core) = w.controller().CoreWebView2() {
                if let Ok(settings) = core.Settings() {
                    let _ = settings.SetAreDefaultContextMenusEnabled(false);
                }
            }
        });
    }
    Ok(win)
}

/// The region selector (M6): created on demand, hidden from capture too.
pub fn create_region(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let data = crate::state::data_dir(app)?.join("webview-main");
    let win = WebviewWindowBuilder::new(app, REGION, WebviewUrl::App("region.html".into()))
        .data_directory(data)
        .title("BrainCue region")
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .inner_size(800.0, 500.0)
        .build()?;
    #[cfg(windows)]
    {
        let raw = win.hwnd()?.0 as isize;
        bc_stealth::set_excluded(raw, true);
    }
    Ok(win)
}
