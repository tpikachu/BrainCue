//! Typing mode (decision 14): the bar takes the focus ON PURPOSE when the user
//! types in Ask, and gives it back to the exact window that had it. If the user
//! goes elsewhere instead (clicks the call, Alt-Tabs), the bar's window
//! procedure ends the mode: the bar becomes non-activating again, and the app's
//! callback blurs the page (a field left focused makes the next click on the
//! bar restore its focus, which activates the bar — measured in M0).

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Some(window that had the focus) while typing mode is on.
static PREV: Mutex<Option<isize>> = Mutex::new(None);
/// Called when typing mode ends because the bar was deactivated.
static ON_END: OnceLock<Box<dyn Fn(EndedBy) + Send + Sync>> = OnceLock::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndedBy {
    /// Enter / Esc: focus handed back to the previous window.
    GaveBack,
    /// The user went elsewhere first.
    Deactivated,
}

#[derive(Clone, Debug)]
pub struct Outcome {
    /// Typing mode is now on (begin) / off (end).
    pub ok: bool,
    /// The bar (begin) or the previous window (end) is now the foreground.
    pub foreground_ok: bool,
    pub ms: f64,
    pub prev: isize,
}

pub fn is_on() -> bool {
    PREV.lock().map(|p| p.is_some()).unwrap_or(false)
}

/// Take the focus on purpose. Must follow a click on the bar (Windows only lets
/// the process that received the last input take the foreground).
pub fn begin(raw: isize) -> Outcome {
    let t = Instant::now();
    let mut slot = PREV.lock().unwrap();
    if let Some(prev) = *slot {
        return Outcome {
            ok: true,
            foreground_ok: crate::foreground() == raw,
            ms: 0.0,
            prev,
        };
    }
    let prev = crate::foreground();
    crate::set_no_activate(raw, false);
    let ok = imp::set_foreground(raw);
    let fg = wait_for(raw);
    *slot = Some(prev);
    Outcome {
        ok,
        foreground_ok: fg,
        ms: t.elapsed().as_secs_f64() * 1000.0,
        prev,
    }
}

/// Give the focus back to the window that had it (Enter / Esc).
pub fn end(raw: isize) -> Outcome {
    let t = Instant::now();
    let Some(prev) = PREV.lock().unwrap().take() else {
        return Outcome {
            ok: false,
            foreground_ok: false,
            ms: 0.0,
            prev: 0,
        };
    };
    crate::set_no_activate(raw, true);
    let ok = imp::set_foreground(prev);
    let fg = wait_for(prev);
    Outcome {
        ok,
        foreground_ok: fg,
        ms: t.elapsed().as_secs_f64() * 1000.0,
        prev,
    }
}

fn wait_for(target: isize) -> bool {
    let deadline = Instant::now() + Duration::from_millis(200);
    while crate::foreground() != target && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(1));
    }
    crate::foreground() == target
}

/// Install the end-on-deactivation hook on the bar. Must run on the window's
/// UI thread. `on_end` runs when typing mode ends because the user went
/// elsewhere (blur the page there).
pub fn install(raw: isize, on_end: impl Fn(EndedBy) + Send + Sync + 'static) {
    let _ = ON_END.set(Box::new(on_end));
    imp::subclass(raw);
}

#[cfg(windows)]
mod imp {
    use super::{EndedBy, ON_END, PREV};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::{SetForegroundWindow, WM_ACTIVATE};

    pub fn set_foreground(raw: isize) -> bool {
        unsafe { SetForegroundWindow(crate::hwnd(raw)) }.as_bool()
    }

    unsafe extern "system" fn proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
        if msg == WM_ACTIVATE && (wp.0 & 0xffff) == 0 {
            let ended = PREV.lock().ok().and_then(|mut p| p.take()).is_some();
            if ended {
                crate::set_no_activate(w.0 as isize, true);
                if let Some(f) = ON_END.get() {
                    f(EndedBy::Deactivated);
                }
            }
        }
        DefSubclassProc(w, msg, wp, lp)
    }

    pub fn subclass(raw: isize) {
        unsafe {
            let _ = SetWindowSubclass(crate::hwnd(raw), Some(proc), 0xBC03, 0);
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn set_foreground(_: isize) -> bool {
        false
    }
    pub fn subclass(_: isize) {}
}
