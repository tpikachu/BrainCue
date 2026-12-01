//! Stealth for one top-level window, Windows only (PLAN §5 `stealth`).
//!
//! - **Capture exclusion:** `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`,
//!   set directly (not through Tauri's `content_protected`, so the value is
//!   known and can be read back).
//! - **Kept applied:** some screen capturers strip the flag (2.x measured the
//!   DeskIn remote-desktop viewer doing it about every 5.4 s). An off-thread
//!   loop reads the real affinity and restores it. As in 2.x, the loop uses
//!   `timeBeginPeriod(1)` and a native `Sleep(1)`, because ordinary timers on
//!   Windows tick at ~15.6 ms; it heals with the raw call only.
//! - **No taskbar, no Alt-Tab:** `WS_EX_TOOLWINDOW`, never `WS_EX_APPWINDOW`.
//! - **Never takes focus:** `WS_EX_NOACTIVATE`; shown with
//!   `SW_SHOWNOACTIVATE`, and every move/resize/top-most call passes
//!   `SWP_NOACTIVATE`.
//!
//! Window handles cross threads as `isize`: affinity is not thread-affine
//! (2.x tested setting it from a worker thread on a main-thread window).

use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Instant;

use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::Media::timeBeginPeriod;
use windows::Win32::System::Threading::Sleep;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowDisplayAffinity, GetWindowLongPtrW, SetLayeredWindowAttributes, SetWindowDisplayAffinity,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_TOPMOST, LWA_ALPHA, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE, WDA_EXCLUDEFROMCAPTURE,
    WDA_NONE, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};

pub const EXCLUDE: u32 = WDA_EXCLUDEFROMCAPTURE.0;

#[inline]
pub fn hwnd(raw: isize) -> HWND {
    HWND(raw as *mut c_void)
}

/// The window's real capture affinity, from the OS (None if unreadable).
pub fn affinity(raw: isize) -> Option<u32> {
    let mut v = 0u32;
    unsafe { GetWindowDisplayAffinity(hwnd(raw), &mut v) }.ok().map(|_| v)
}

pub fn set_excluded(raw: isize, on: bool) -> bool {
    let value = if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
    unsafe { SetWindowDisplayAffinity(hwnd(raw), value) }.is_ok()
}

fn ex_style(raw: isize) -> isize {
    unsafe { GetWindowLongPtrW(hwnd(raw), GWL_EXSTYLE) }
}

fn set_ex_style(raw: isize, style: isize) {
    unsafe {
        SetWindowLongPtrW(hwnd(raw), GWL_EXSTYLE, style);
        // Re-apply the frame so the shell sees the new tool-window style.
        let _ = SetWindowPos(
            hwnd(raw),
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

/// Tool window (no taskbar button, not in Alt-Tab) that never activates.
pub fn make_bar_style(raw: isize) {
    let s = ex_style(raw);
    let s = (s | WS_EX_TOOLWINDOW.0 as isize | WS_EX_NOACTIVATE.0 as isize) & !(WS_EX_APPWINDOW.0 as isize);
    set_ex_style(raw, s);
}

/// Whole-window opacity (the "Transparency" slider, done by the OS): a
/// layered window with a constant alpha.
pub fn set_window_alpha(raw: isize, alpha: u8) -> bool {
    let s = ex_style(raw) | WS_EX_LAYERED.0 as isize;
    set_ex_style(raw, s);
    unsafe { SetLayeredWindowAttributes(hwnd(raw), COLORREF(0), alpha, LWA_ALPHA) }.is_ok()
}

/// Click-through: the mouse passes to whatever is under the bar.
pub fn set_click_through(raw: isize, on: bool) {
    let s = ex_style(raw);
    let s = if on {
        s | WS_EX_TRANSPARENT.0 as isize | WS_EX_LAYERED.0 as isize
    } else {
        s & !(WS_EX_TRANSPARENT.0 as isize)
    };
    set_ex_style(raw, s);
}

/// Re-apply the exclusion if (and only if) the OS reports it gone. Measured
/// in M0: hiding a non-layered window (`SW_HIDE`) clears its affinity to 0,
/// so a bar must never be re-shown without this check first.
pub fn ensure_excluded(raw: isize) -> bool {
    match affinity(raw) {
        Some(EXCLUDE) => true,
        _ => set_excluded(raw, true),
    }
}

/// Show without activating, and keep it above normal windows.
pub fn show_no_activate(raw: isize) {
    unsafe {
        let _ = ShowWindow(hwnd(raw), SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(hwnd(raw), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

pub fn hide(raw: isize) {
    unsafe {
        let _ = ShowWindow(hwnd(raw), SW_HIDE);
    }
}

/// Move and/or resize without activating or changing z-order.
pub fn place(raw: isize, x: i32, y: i32, w: i32, h: i32) {
    unsafe {
        let _ = SetWindowPos(hwnd(raw), None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// The same, without waiting for the window's UI thread (stress: issuing a move
/// must not be throttled by the web view's repaint). Moves APPLIED are counted
/// separately (focus::WINDOWPOS_CHANGED).
pub fn place_async(raw: isize, x: i32, y: i32, w: i32, h: i32) {
    unsafe {
        let _ = SetWindowPos(hwnd(raw), None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE | windows::Win32::UI::WindowsAndMessaging::SWP_ASYNCWINDOWPOS);
    }
}

pub fn ex_style_flags(raw: isize) -> Vec<&'static str> {
    let s = ex_style(raw);
    let mut out = Vec::new();
    for (bit, name) in [
        (WS_EX_TOOLWINDOW.0, "TOOLWINDOW"),
        (WS_EX_NOACTIVATE.0, "NOACTIVATE"),
        (WS_EX_APPWINDOW.0, "APPWINDOW"),
        (WS_EX_LAYERED.0, "LAYERED"),
        (WS_EX_TRANSPARENT.0, "TRANSPARENT"),
    ] {
        if s & bit as isize != 0 {
            out.push(name);
        }
    }
    out
}

/// One event the heal loop reports (sent to the logger thread; the loop
/// itself never does I/O).
pub enum HealEvent {
    /// The OS showed a stripped affinity (`prev`), restored in `restore_us`.
    Healed { n: u64, at_ms: f64, prev: u32, restore_us: f64, ok: bool },
}

/// The off-thread detect-and-heal loop (the 2.x round-7 fix, ported).
pub struct Healer {
    /// Last heal's timestamp (µs since `t0`), for the self-strip bench.
    pub last_heal_us: Arc<AtomicU64>,
}

impl Healer {
    pub fn start(raw: isize, t0: Instant, tx: Sender<HealEvent>) -> Healer {
        let last_heal_us = Arc::new(AtomicU64::new(0));
        let l = last_heal_us.clone();
        let mut heals: u64 = 0;
        std::thread::Builder::new()
            .name("stealth-heal".into())
            .spawn(move || {
                unsafe {
                    timeBeginPeriod(1);
                }
                loop {
                    {
                        if let Some(aff) = affinity(raw) {
                            if aff != EXCLUDE {
                                let a = Instant::now();
                                let ok = set_excluded(raw, true);
                                let done = Instant::now();
                                let at = done.duration_since(t0);
                                l.store(at.as_micros() as u64, Ordering::Release);
                                heals += 1;
                                let _ = tx.send(HealEvent::Healed {
                                    n: heals,
                                    at_ms: at.as_secs_f64() * 1000.0,
                                    prev: aff,
                                    restore_us: done.duration_since(a).as_secs_f64() * 1e6,
                                    ok,
                                });
                            }
                        }
                    }
                    unsafe { Sleep(1) };
                }
            })
            .expect("heal thread");
        Healer { last_heal_us }
    }
}

// ---- Focus: the bar must never take it (M0 "Clicks") ------------------------
//
// WS_EX_NOACTIVATE alone is NOT enough with WebView2 (measured in M0: every
// click on a control made the bar the foreground window). These are the
// candidate fixes, switchable for the experiment:
//   FIX_MA      answer WM_MOUSEACTIVATE with MA_NOACTIVATE on the bar window;
//   FIX_CHILD   put WS_EX_NOACTIVATE on the bar's child windows too (WebView2's
//               input windows, some owned by msedgewebview2.exe);
//   FIX_RESTORE if the bar IS activated anyway, hand the foreground straight
//               back to the window that lost it (a fallback, not a fix: the
//               call window still loses focus for that moment — measured).
pub mod focus {
    use super::hwnd;
    use serde_json::{json, Value};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::mpsc::Sender;
    use std::sync::{Mutex, OnceLock};
    use std::time::Instant;
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumChildWindows, GetClassNameW, GetWindowLongPtrW, GetWindowThreadProcessId, SetForegroundWindow,
        SetWindowLongPtrW, GWL_EXSTYLE, MA_NOACTIVATE, WM_ACTIVATE, WM_MOUSEACTIVATE, WM_SETFOCUS,
        WS_EX_NOACTIVATE,
    };

    /// Moves/resizes the window actually applied (WM_WINDOWPOSCHANGED), for stress.
    pub static WINDOWPOS_CHANGED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    /// Typing mode: Some(window that had the focus) while the user types in Ask.
    pub static TYPING: Mutex<Option<isize>> = Mutex::new(None);
    /// Runs when typing mode ends because the user went elsewhere (blurs the page).
    pub static ON_TYPING_END: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

    pub const FIX_MA: u32 = 1;
    pub const FIX_CHILD: u32 = 2;
    pub const FIX_RESTORE: u32 = 4;
    static FIXES: AtomicU32 = AtomicU32::new(0);
    static LOG: OnceLock<Mutex<Sender<Value>>> = OnceLock::new();
    static T0: OnceLock<Instant> = OnceLock::new();

    fn log(v: Value) {
        if let Some(m) = LOG.get() {
            if let Ok(tx) = m.lock() {
                let _ = tx.send(v);
            }
        }
    }
    fn ms() -> f64 {
        T0.get().map(|t| t.elapsed().as_secs_f64() * 1000.0).unwrap_or(0.0)
    }

    pub fn parse(s: &str) -> u32 {
        s.split(',').fold(0, |a, f| {
            a | match f.trim() {
                "ma" => FIX_MA,
                "child" => FIX_CHILD,
                "restore" => FIX_RESTORE,
                "all" => FIX_MA | FIX_CHILD | FIX_RESTORE,
                _ => 0,
            }
        })
    }

    unsafe extern "system" fn proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
        let fixes = FIXES.load(Ordering::Relaxed);
        match msg {
            WM_MOUSEACTIVATE if fixes & FIX_MA != 0 => {
                log(json!({ "ev": "focus", "msg": "WM_MOUSEACTIVATE", "answered": "MA_NOACTIVATE", "t_ms": ms() }));
                return LRESULT(MA_NOACTIVATE as isize);
            }
            WM_ACTIVATE => {
                let state = (wp.0 & 0xffff) as u32; // 0 inactive, 1 active, 2 click-active
                let other = lp.0;
                log(json!({ "ev": "focus", "msg": "WM_ACTIVATE", "state": state, "other_hwnd": other, "t_ms": ms() }));
                // Typing mode ends when the user goes elsewhere (clicks the call,
                // Alt-Tabs): the bar becomes non-activating again, and the focus
                // stays where the user put it.
                if state == 0 {
                    if let Some(prev) = TYPING.lock().ok().and_then(|mut t| t.take()) {
                        let ex = GetWindowLongPtrW(w, GWL_EXSTYLE);
                        SetWindowLongPtrW(w, GWL_EXSTYLE, ex | WS_EX_NOACTIVATE.0 as isize);
                        // Blur the page too: a field left focused makes the next
                        // click on the bar restore its focus — which activates
                        // the bar (measured in M0).
                        if let Some(f) = ON_TYPING_END.get() {
                            f();
                        }
                        log(json!({ "ev": "typing-ended", "why": "bar deactivated", "prev_hwnd": prev, "now_active_hwnd": other, "t_ms": ms() }));
                    }
                }
                if state != 0 && other != 0 && fixes & FIX_RESTORE != 0 {
                    let ok = SetForegroundWindow(HWND(other as *mut core::ffi::c_void)).as_bool();
                    log(json!({ "ev": "focus", "msg": "restored", "to_hwnd": other, "ok": ok, "t_ms": ms() }));
                }
            }
            windows::Win32::UI::WindowsAndMessaging::WM_WINDOWPOSCHANGED => {
                WINDOWPOS_CHANGED.fetch_add(1, Ordering::Relaxed);
            }
            WM_SETFOCUS => {
                log(json!({ "ev": "focus", "msg": "WM_SETFOCUS", "from_hwnd": wp.0, "t_ms": ms() }));
            }
            _ => {}
        }
        DefSubclassProc(w, msg, wp, lp)
    }

    /// Must run on the window's own (UI) thread.
    pub fn install(raw: isize, fixes: u32, t0: Instant, tx: Sender<Value>) {
        FIXES.store(fixes, Ordering::Relaxed);
        let _ = LOG.set(Mutex::new(tx));
        let _ = T0.set(t0);
        unsafe {
            let _ = SetWindowSubclass(hwnd(raw), Some(proc), 0xB0C3, 0);
        }
    }

    unsafe extern "system" fn collect(w: HWND, l: LPARAM) -> BOOL {
        (*(l.0 as *mut Vec<isize>)).push(w.0 as isize);
        BOOL(1)
    }

    /// The bar's child windows: (hwnd, pid, class, ex-style).
    pub fn children(raw: isize) -> Vec<(isize, u32, String, isize)> {
        let mut v: Vec<isize> = Vec::new();
        unsafe {
            let _ = EnumChildWindows(Some(hwnd(raw)), Some(collect), LPARAM(&mut v as *mut _ as isize));
        }
        v.into_iter()
            .map(|c| {
                let w = hwnd(c);
                let mut pid = 0u32;
                let mut b = [0u16; 128];
                unsafe {
                    GetWindowThreadProcessId(w, Some(&mut pid));
                }
                let n = unsafe { GetClassNameW(w, &mut b) };
                (c, pid, String::from_utf16_lossy(&b[..n.max(0) as usize]), unsafe { GetWindowLongPtrW(w, GWL_EXSTYLE) })
            })
            .collect()
    }

    /// FIX_CHILD: keep WS_EX_NOACTIVATE on every child (WebView2 creates them late).
    pub fn watch_children(raw: isize) {
        std::thread::spawn(move || {
            let mut seen = std::collections::HashSet::new();
            loop {
                for (c, pid, class, ex) in children(raw) {
                    if seen.insert(c) {
                        log(json!({ "ev": "child", "hwnd": c, "pid": pid, "class": class, "ex": ex, "t_ms": ms() }));
                    }
                    if FIXES.load(Ordering::Relaxed) & FIX_CHILD != 0 && ex & WS_EX_NOACTIVATE.0 as isize == 0 {
                        let prev = unsafe { SetWindowLongPtrW(hwnd(c), GWL_EXSTYLE, ex | WS_EX_NOACTIVATE.0 as isize) };
                        let now = unsafe { GetWindowLongPtrW(hwnd(c), GWL_EXSTYLE) };
                        log(json!({ "ev": "child-noactivate", "hwnd": c, "pid": pid, "class": class, "prev": prev, "now": now, "applied": now & WS_EX_NOACTIVATE.0 as isize != 0 }));
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
        });
    }
}

// ---- Focus fix candidate: a low-level mouse hook (FIX_HOOK) -----------------
//
// The click that activates the bar is decided inside WebView2's own input
// window (another process). So the click must never reach it: a WH_MOUSE_LL
// hook on the UI thread swallows button presses over the bar (no window
// receives them, so nothing can activate), and replays left clicks into the
// page as script events. The drag region moves the window natively with
// SWP_NOACTIVATE. Right clicks are swallowed: no context menu at all.
// Keyboard: a never-activated window cannot receive typing (by design of
// Windows) — the Ask field needs an explicit mode; see results/M0.md.
pub mod hook {
    use super::hwnd;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::{Mutex, OnceLock};
    use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetWindowRect, IsWindowVisible, SetWindowPos, SetWindowsHookExW, HHOOK, MSLLHOOKSTRUCT,
        SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, WH_MOUSE_LL, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
        WM_RBUTTONDOWN, WM_RBUTTONUP,
    };

    /// The bar's drag region in client pixels (ui/index.html `.drag`).
    pub const DRAG: (i32, i32, i32, i32) = (8, 8, 104, 48);
    /// The Ask field (ui/index.html `#ask`). A press here is the one click that
    /// is LET THROUGH: typing mode takes the focus on purpose, and Windows only
    /// allows that for the window that received the click itself (a swallowed
    /// click leaves SetForegroundWindow refused — measured in M0).
    pub const ASK: (i32, i32, i32, i32) = (426, 14, 546, 42);
    /// The foreground window just before an Ask click (typing mode hands the
    /// focus back to it), and when that click happened.
    pub static ASK_PREV: AtomicIsize = AtomicIsize::new(0);
    pub static ASK_AT: Mutex<Option<std::time::Instant>> = Mutex::new(None);

    static BAR: AtomicIsize = AtomicIsize::new(0);
    static HOOK: AtomicIsize = AtomicIsize::new(0);
    type Dispatch = Box<dyn Fn(String) + Send + Sync>;
    static DISPATCH: OnceLock<Dispatch> = OnceLock::new();
    /// (cursor at press, window origin at press) while dragging.
    static DRAGGING: Mutex<Option<(POINT, POINT)>> = Mutex::new(None);
    static PRESSED_IN_BAR: Mutex<bool> = Mutex::new(false);

    fn bar_rect() -> Option<RECT> {
        let raw = BAR.load(Ordering::Relaxed);
        if raw == 0 || !unsafe { IsWindowVisible(hwnd(raw)) }.as_bool() {
            return None;
        }
        let mut r = RECT::default();
        unsafe { GetWindowRect(hwnd(raw), &mut r) }.ok().map(|_| r)
    }

    unsafe extern "system" fn proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        let next = || CallNextHookEx(Some(HHOOK(HOOK.load(Ordering::Relaxed) as *mut _)), code, wp, lp);
        if code < 0 {
            return next();
        }
        let m = &*(lp.0 as *const MSLLHOOKSTRUCT);
        let msg = wp.0 as u32;
        // An active drag follows the cursor wherever it goes.
        if let Ok(mut d) = DRAGGING.lock() {
            if let Some((c0, w0)) = *d {
                match msg {
                    WM_MOUSEMOVE => {
                        let raw = BAR.load(Ordering::Relaxed);
                        let _ = SetWindowPos(hwnd(raw), None, w0.x + m.pt.x - c0.x, w0.y + m.pt.y - c0.y, 0, 0, SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSIZE);
                        return next();
                    }
                    WM_LBUTTONUP => {
                        *d = None;
                        return LRESULT(1);
                    }
                    _ => {}
                }
            }
        }
        let Some(r) = bar_rect() else { return next() };
        let inside = m.pt.x >= r.left && m.pt.x < r.right && m.pt.y >= r.top && m.pt.y < r.bottom;
        let (cx, cy) = (m.pt.x - r.left, m.pt.y - r.top);
        match msg {
            WM_LBUTTONDOWN if inside && cx >= ASK.0 && cx < ASK.2 && cy >= ASK.1 && cy < ASK.3 => {
                // Typing mode: remember who had the focus, then let the click
                // through so this window activates the normal way.
                let fg = windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow();
                ASK_PREV.store(fg.0 as isize, Ordering::Relaxed);
                if let Ok(mut t) = ASK_AT.lock() {
                    *t = Some(std::time::Instant::now());
                }
                next()
            }
            WM_LBUTTONDOWN if inside => {
                if cx >= DRAG.0 && cx < DRAG.2 && cy >= DRAG.1 && cy < DRAG.3 {
                    if let Ok(mut d) = DRAGGING.lock() {
                        *d = Some((m.pt, POINT { x: r.left, y: r.top }));
                    }
                } else if let Some(f) = DISPATCH.get() {
                    f(format!("window.__bcPointer && window.__bcPointer({cx},{cy},'down')"));
                }
                if let Ok(mut p) = PRESSED_IN_BAR.lock() {
                    *p = true;
                }
                LRESULT(1)
            }
            WM_LBUTTONUP => {
                let pressed = PRESSED_IN_BAR.lock().map(|mut p| std::mem::replace(&mut *p, false)).unwrap_or(false);
                if pressed {
                    if inside {
                        if let Some(f) = DISPATCH.get() {
                            f(format!("window.__bcPointer && window.__bcPointer({cx},{cy},'up')"));
                        }
                    }
                    LRESULT(1)
                } else {
                    next()
                }
            }
            WM_RBUTTONDOWN | WM_RBUTTONUP if inside => LRESULT(1),
            _ => next(),
        }
    }

    /// Option (b) as the PM specified it: the hook exists ONLY while the
    /// pointer is near the bar. A dedicated thread (with its own message
    /// loop, which a low-level hook needs) polls the cursor every `poll_ms`
    /// and installs the hook when the pointer comes within `margin` px of the
    /// bar, removing it when it leaves. Reports installs, time hooked and its
    /// own CPU time.
    pub fn install_polled(raw: isize, dispatch: Dispatch, poll_ms: u32, margin: i32, log: std::sync::mpsc::Sender<serde_json::Value>) {
        use serde_json::json;
        use windows::Win32::Foundation::FILETIME;
        use windows::Win32::Media::timeBeginPeriod;
        use windows::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
        use windows::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, GetCursorPos, MsgWaitForMultipleObjects, PeekMessageW, TranslateMessage,
            UnhookWindowsHookEx, MSG, PM_REMOVE, QS_ALLINPUT,
        };
        BAR.store(raw, Ordering::Relaxed);
        let _ = DISPATCH.set(dispatch);
        std::thread::Builder::new()
            .name("mouse-hook-poll".into())
            .spawn(move || unsafe {
                timeBeginPeriod(1);
                let module = GetModuleHandleW(None).ok();
                let (mut installs, mut polls) = (0u64, 0u64);
                let mut hooked_since: Option<std::time::Instant> = None;
                let mut hooked_ms = 0f64;
                let started = std::time::Instant::now();
                let mut last_report = started;
                loop {
                    let _ = MsgWaitForMultipleObjects(None, false, poll_ms, QS_ALLINPUT);
                    let mut msg = MSG::default();
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    polls += 1;
                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    let busy = DRAGGING.lock().map(|d| d.is_some()).unwrap_or(false) || PRESSED_IN_BAR.lock().map(|p| *p).unwrap_or(false);
                    let near = busy
                        || bar_rect().is_some_and(|r| {
                            pt.x >= r.left - margin && pt.x < r.right + margin && pt.y >= r.top - margin && pt.y < r.bottom + margin
                        });
                    let hooked = HOOK.load(Ordering::Relaxed) != 0;
                    if near && !hooked {
                        if let Ok(h) = SetWindowsHookExW(WH_MOUSE_LL, Some(proc), module.map(|m| m.into()), 0) {
                            HOOK.store(h.0 as isize, Ordering::Relaxed);
                            installs += 1;
                            hooked_since = Some(std::time::Instant::now());
                        }
                    } else if !near && hooked {
                        let _ = UnhookWindowsHookEx(HHOOK(HOOK.swap(0, Ordering::Relaxed) as *mut _));
                        if let Some(t) = hooked_since.take() {
                            hooked_ms += t.elapsed().as_secs_f64() * 1000.0;
                        }
                    }
                    if last_report.elapsed().as_secs() >= 10 {
                        let (mut c, mut e, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
                        let _ = GetThreadTimes(GetCurrentThread(), &mut c, &mut e, &mut k, &mut u);
                        let ft = |f: FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 10_000.0;
                        let wall = started.elapsed().as_secs_f64() * 1000.0;
                        let cpu = ft(k) + ft(u);
                        let _ = log.send(json!({
                            "ev": "hook-poll", "poll_ms": poll_ms, "margin": margin, "polls": polls, "installs": installs,
                            "hooked_ms": hooked_ms + hooked_since.map(|t| t.elapsed().as_secs_f64() * 1000.0).unwrap_or(0.0),
                            "thread_cpu_ms": cpu, "wall_ms": wall, "cpu_percent_of_one_core": cpu / wall * 100.0,
                        }));
                        last_report = std::time::Instant::now();
                    }
                }
            })
            .expect("hook poll thread");
    }

    /// Must run on a thread with a message loop (the UI thread).
    pub fn install(raw: isize, dispatch: Dispatch) -> bool {
        BAR.store(raw, Ordering::Relaxed);
        let _ = DISPATCH.set(dispatch);
        let module = unsafe { GetModuleHandleW(None) }.ok();
        match unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(proc), module.map(|m| m.into()), 0) } {
            Ok(h) => {
                HOOK.store(h.0 as isize, Ordering::Relaxed);
                true
            }
            Err(_) => false,
        }
    }
}
