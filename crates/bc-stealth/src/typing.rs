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
    let prev = {
        let mut slot = PREV.lock().unwrap();
        if let Some(prev) = *slot {
            return Outcome {
                ok: true,
                foreground_ok: crate::foreground() == raw,
                ms: 0.0,
                prev,
            };
        }
        // Typing is "on" BEFORE the bar activates, so the window procedure
        // lets this activation stand (it bounces any other). The lock is
        // released first: the procedure reads it during the activation.
        let prev = crate::foreground();
        *slot = Some(prev);
        prev
    };
    crate::set_no_activate(raw, false);
    let ok = imp::set_foreground(raw);
    let fg = wait_for(raw);
    if !fg {
        // Windows refused the foreground: typing mode stays off.
        PREV.lock().unwrap().take();
        crate::set_no_activate(raw, true);
    }
    Outcome {
        ok,
        foreground_ok: fg,
        ms: t.elapsed().as_secs_f64() * 1000.0,
        prev,
    }
}

/// The window typing mode will hand the focus back to, while it is on.
pub fn prev() -> Option<isize> {
    PREV.lock().ok().and_then(|p| *p)
}

/// Give the focus back to the window that had it (Enter / Esc).
pub fn end(raw: isize) -> Outcome {
    end_with(raw, imp::set_foreground)
}

/// [`end`], with the caller choosing how the focus is handed back. The app
/// activates its own main window on its own thread when that is the previous
/// window (M1 §5, decision 17).
pub fn end_with(raw: isize, give_back: impl FnOnce(isize) -> bool) -> Outcome {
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
    let ok = give_back(prev);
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

/// Activate a window that runs on the CALLING thread (the app's own main
/// window, on the same UI thread as the bar): `SetActiveWindow`, which needs
/// no foreground permission within a thread, then the foreground and the
/// keyboard focus. No synthetic key presses (a synthetic Alt reached the bar's
/// WebView2 and it took the focus back — M2). Must run on that window's
/// thread; returns whether it is now the foreground window.
pub fn activate_on_own_thread(raw: isize) -> bool {
    imp::activate_own(raw)
}

/// The id of the thread that owns a window (to marshal
/// [`activate_on_own_thread`] onto it).
pub fn window_thread(raw: isize) -> u32 {
    imp::window_thread(raw)
}

/// The calling thread's id.
pub fn current_thread() -> u32 {
    imp::current_thread()
}

/// How many times the bar was activated outside typing mode and handed the
/// activation back (logs and tests).
pub fn bounces() -> u32 {
    imp::bounces()
}

/// How many of those hand-backs went to a window in ANOTHER process (a call
/// app). Expected to stay 0 in normal use; anything else is a finding (M6).
pub fn cross_process_bounces() -> u32 {
    imp::cross_process_bounces()
}

#[cfg(windows)]
mod imp {
    use super::{EndedBy, ON_END, PREV};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{SetActiveWindow, SetFocus};
    use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId, IsWindow, IsWindowVisible, PostMessageW, SetForegroundWindow,
        WM_ACTIVATE, WM_APP,
    };

    pub fn set_foreground(raw: isize) -> bool {
        unsafe { SetForegroundWindow(crate::hwnd(raw)) }.as_bool()
    }

    pub fn activate_own(raw: isize) -> bool {
        let h = crate::hwnd(raw);
        unsafe {
            let _ = SetActiveWindow(h);
            let _ = SetForegroundWindow(h);
            let _ = SetFocus(Some(h));
            GetForegroundWindow() == h
        }
    }

    pub fn window_thread(raw: isize) -> u32 {
        unsafe { GetWindowThreadProcessId(crate::hwnd(raw), None) }
    }

    pub fn current_thread() -> u32 {
        unsafe { GetCurrentThreadId() }
    }

    pub fn bounces() -> u32 {
        BOUNCES.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn cross_process_bounces() -> u32 {
        CROSS_PROCESS.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Posted to the bar to hand an activation it shouldn't have back.
    const WM_BOUNCE: u32 = WM_APP + 0x0BC3;
    static BOUNCES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    static CROSS_PROCESS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    unsafe extern "system" fn proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
        // Outside typing mode the bar must never stay active (decision 14).
        // Something can still activate it — Chromium's own focus calls do when
        // the window in front shares the bar's input queue (BrainCue's main
        // window; M1 §5). Hand the activation back to the window that lost
        // it, after this message (changing activation inside WM_ACTIVATE is
        // unsafe).
        if msg == WM_ACTIVATE && (wp.0 & 0xffff) != 0 && !super::is_on() && lp.0 != 0 {
            let _ = PostMessageW(Some(w), WM_BOUNCE, WPARAM(lp.0 as usize), LPARAM(0));
        }
        if msg == WM_BOUNCE {
            let other = HWND(wp.0 as *mut core::ffi::c_void);
            BOUNCES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if !super::is_on()
                && !other.is_invalid()
                && IsWindow(Some(other)).as_bool()
                && IsWindowVisible(other).as_bool()
            {
                crate::set_no_activate(w.0 as isize, true);
                if window_thread(other.0 as isize) == current_thread() {
                    let _ = SetActiveWindow(other);
                } else {
                    let mut pid = 0u32;
                    GetWindowThreadProcessId(other, Some(&mut pid));
                    if pid != std::process::id() {
                        CROSS_PROCESS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                    let _ = SetForegroundWindow(other);
                }
            }
            return LRESULT(0);
        }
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
    pub fn activate_own(_: isize) -> bool {
        false
    }
    pub fn window_thread(_: isize) -> u32 {
        0
    }
    pub fn current_thread() -> u32 {
        0
    }
    pub fn bounces() -> u32 {
        0
    }
    pub fn cross_process_bounces() -> u32 {
        0
    }
    pub fn subclass(_: isize) {}
}
