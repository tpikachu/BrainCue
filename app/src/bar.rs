//! The live bar's lifecycle: show and hide with the heal loop running only
//! while the bar is visible (PM decision 17), its size and place, and typing
//! mode's hand-back.
//!
//! Show order: start the loop → check and restore the flag → show.
//! Hide order: hide → stop the loop.

use crate::ipc::{events, BarStatus, TypingEnd, TypingEnded, TypingResult};
use crate::state::AppState;
use crate::windows::{BAR, MAIN};
use tauri::{AppHandle, Emitter, Manager};

/// The bar's width and heights, in logical pixels (design: LiveIdle).
pub const WIDTH: f64 = 720.0;
pub const HEIGHT: f64 = 72.0;
/// With the one-time shortcut card under it.
pub const HEIGHT_WITH_CARD: f64 = 272.0;

/// What a show did, for the self-test.
#[derive(Clone, Debug, serde::Serialize)]
pub struct ShowReport {
    pub loop_running_before_show: bool,
    pub affinity_before_show: Option<u32>,
    pub was_visible: bool,
}

pub fn status(app: &AppHandle) -> BarStatus {
    let state = app.state::<AppState>();
    let visible = app
        .get_webview_window(BAR)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    let guard = state.bar.lock().unwrap();
    let (excluded, heals, healing) = match guard.as_ref() {
        Some(b) => (
            bc_stealth::affinity(b.hwnd) == Some(bc_stealth::EXCLUDE),
            b.heals() as u32,
            b.healer.is_some(),
        ),
        None => (false, 0, false),
    };
    BarStatus {
        visible,
        excluded,
        heals,
        healing,
    }
}

/// Show without taking the focus: loop first, flag next, window last.
pub fn show(app: &AppHandle) -> ShowReport {
    let state = app.state::<AppState>();
    let was_visible = app
        .get_webview_window(BAR)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    let report = {
        let mut guard = state.bar.lock().unwrap();
        let Some(b) = guard.as_mut() else {
            return ShowReport {
                loop_running_before_show: false,
                affinity_before_show: None,
                was_visible,
            };
        };
        if b.healer.is_none() {
            b.healer = Some(bc_stealth::Healer::start(b.hwnd, state.heal_schedule, |e| {
                tracing::debug!(n = e.n, prev = e.prev, ok = e.ok, "bar capture flag restored");
            }));
        }
        bc_stealth::ensure_excluded(b.hwnd);
        let r = ShowReport {
            loop_running_before_show: b.healer.is_some(),
            affinity_before_show: bc_stealth::affinity(b.hwnd),
            was_visible,
        };
        bc_stealth::show(b.hwnd);
        r
    };
    let _ = app.emit(events::BAR_STATE, status(app));
    report
}

/// Hide, then stop the loop.
pub fn hide(app: &AppHandle) {
    let state = app.state::<AppState>();
    {
        let mut guard = state.bar.lock().unwrap();
        if let Some(b) = guard.as_mut() {
            bc_stealth::hide(b.hwnd);
            if let Some(h) = b.healer.take() {
                h.stop();
                b.past_heals += h.heals.load(std::sync::atomic::Ordering::Relaxed);
            }
        }
    }
    let _ = app.emit(events::BAR_STATE, status(app));
}

/// Top centre of the monitor the bar belongs on (under the webcam), at the
/// given height. Test runs use the second monitor (`BRAINCUE_TEST_SCREEN2`).
pub fn place(app: &AppHandle, height: f64) {
    let Some(win) = app.get_webview_window(BAR) else { return };
    let monitor = crate::windows::test_monitor(app)
        .or_else(|| app.primary_monitor().ok().flatten())
        .or_else(|| win.current_monitor().ok().flatten());
    let Some(m) = monitor else { return };
    let scale = m.scale_factor();
    let w = (WIDTH * scale).round() as i32;
    let h = (height * scale).round() as i32;
    let x = m.position().x + (m.size().width as i32 - w) / 2;
    let y = m.position().y + (12.0 * scale).round() as i32;
    if let Some(b) = app.state::<AppState>().bar.lock().unwrap().as_ref() {
        bc_stealth::place(b.hwnd, x, y, w, h);
    }
}

/// Activate our own main window from its UI thread (the bar's thread too).
/// Commands already run there; anything else is marshalled and waited for.
///
/// Not Tauri's `set_focus()`: measured in M2, it reached the main window and
/// lost it again within 20 ms — its foreground "hack" sends a synthetic Alt
/// press, which the bar's WebView2 received and used to take the focus back.
fn activate_main(app: &AppHandle, main: isize) -> bool {
    use bc_stealth::typing::{activate_on_own_thread, current_thread, window_thread};
    if current_thread() == window_thread(main) {
        return activate_on_own_thread(main);
    }
    let (tx, rx) = std::sync::mpsc::channel();
    if app
        .run_on_main_thread(move || {
            let _ = tx.send(activate_on_own_thread(main));
        })
        .is_err()
    {
        return false;
    }
    rx.recv_timeout(std::time::Duration::from_millis(500)).unwrap_or(false)
}

/// Typing mode off (Enter / Esc). If the focus came from our own main window,
/// activate it on its own thread (decision 17, see [`activate_main`]);
/// otherwise hand it back to the exact window that had it.
pub fn typing_end(app: &AppHandle) -> TypingResult {
    let state = app.state::<AppState>();
    let Some(raw) = state.bar.lock().unwrap().as_ref().map(|b| b.hwnd) else {
        return TypingResult {
            on: false,
            focus_ok: false,
            ms: 0.0,
        };
    };
    let main = app.get_webview_window(MAIN);
    let main_hwnd = main.as_ref().and_then(|w| w.hwnd().ok()).map(|h| h.0 as isize);
    let o = match (bc_stealth::typing::prev(), main_hwnd) {
        (Some(prev), Some(m)) if prev == m => {
            let app = app.clone();
            bc_stealth::typing::end_with(raw, move |_| activate_main(&app, m))
        }
        _ => bc_stealth::typing::end(raw),
    };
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
