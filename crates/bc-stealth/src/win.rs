//! Window operations for the bar. All take the HWND as `isize`.

/// `WDA_EXCLUDEFROMCAPTURE`.
pub const EXCLUDE: u32 = 0x11;

#[cfg(windows)]
mod imp {
    use super::EXCLUDE;
    use std::ffi::c_void;
    use windows::Win32::Foundation::{COLORREF, HWND};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowDisplayAffinity, GetWindowLongPtrW, SetLayeredWindowAttributes,
        SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_TOPMOST, LWA_ALPHA,
        SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE,
        WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_EX_TRANSPARENT,
    };

    #[inline]
    pub(crate) fn hwnd(raw: isize) -> HWND {
        HWND(raw as *mut c_void)
    }

    /// The window's real capture affinity, from the OS.
    pub fn affinity(raw: isize) -> Option<u32> {
        let mut v = 0u32;
        unsafe { GetWindowDisplayAffinity(hwnd(raw), &mut v) }.ok().map(|_| v)
    }

    pub fn set_excluded(raw: isize, on: bool) -> bool {
        let value = if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
        unsafe { SetWindowDisplayAffinity(hwnd(raw), value) }.is_ok()
    }

    /// Restore the exclusion only if the OS reports it gone (a hide clears it).
    pub fn ensure_excluded(raw: isize) -> bool {
        match affinity(raw) {
            Some(EXCLUDE) => true,
            _ => set_excluded(raw, true),
        }
    }

    fn ex_style(raw: isize) -> isize {
        unsafe { GetWindowLongPtrW(hwnd(raw), GWL_EXSTYLE) }
    }

    fn set_ex_style(raw: isize, style: isize) {
        unsafe {
            SetWindowLongPtrW(hwnd(raw), GWL_EXSTYLE, style);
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
        let s =
            (ex_style(raw) | WS_EX_TOOLWINDOW.0 as isize | WS_EX_NOACTIVATE.0 as isize) & !(WS_EX_APPWINDOW.0 as isize);
        set_ex_style(raw, s);
    }

    pub fn set_no_activate(raw: isize, on: bool) {
        let s = ex_style(raw);
        let s = if on {
            s | WS_EX_NOACTIVATE.0 as isize
        } else {
            s & !(WS_EX_NOACTIVATE.0 as isize)
        };
        set_ex_style(raw, s);
    }

    /// Whole-window opacity (the Transparency slider): a layered window.
    pub fn set_window_alpha(raw: isize, alpha: u8) -> bool {
        set_ex_style(raw, ex_style(raw) | WS_EX_LAYERED.0 as isize);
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

    /// Show without activating (exclusion checked first), above normal windows.
    pub fn show(raw: isize) {
        ensure_excluded(raw);
        unsafe {
            let _ = ShowWindow(hwnd(raw), SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                hwnd(raw),
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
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

    pub fn foreground() -> isize {
        unsafe { GetForegroundWindow() }.0 as isize
    }

    /// Extended-style names, for logs and tests.
    pub fn style_flags(raw: isize) -> Vec<&'static str> {
        let s = ex_style(raw);
        [
            (WS_EX_TOOLWINDOW.0, "TOOLWINDOW"),
            (WS_EX_NOACTIVATE.0, "NOACTIVATE"),
            (WS_EX_APPWINDOW.0, "APPWINDOW"),
            (WS_EX_LAYERED.0, "LAYERED"),
            (WS_EX_TRANSPARENT.0, "TRANSPARENT"),
        ]
        .into_iter()
        .filter(|(bit, _)| s & *bit as isize != 0)
        .map(|(_, n)| n)
        .collect()
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn affinity(_: isize) -> Option<u32> {
        None
    }
    pub fn set_excluded(_: isize, _: bool) -> bool {
        false
    }
    pub fn ensure_excluded(_: isize) -> bool {
        false
    }
    pub fn make_bar_style(_: isize) {}
    pub fn set_no_activate(_: isize, _: bool) {}
    pub fn set_window_alpha(_: isize, _: u8) -> bool {
        false
    }
    pub fn set_click_through(_: isize, _: bool) {}
    pub fn show(_: isize) {}
    pub fn hide(_: isize) {}
    pub fn place(_: isize, _: i32, _: i32, _: i32, _: i32) {}
    pub fn foreground() -> isize {
        0
    }
    pub fn style_flags(_: isize) -> Vec<&'static str> {
        Vec::new()
    }
}

#[cfg(windows)]
pub(crate) use imp::hwnd;
pub use imp::*;

/// Prepare a freshly created (still hidden) window as the live bar: tool
/// window, no-activate, and excluded from capture BEFORE its first show.
/// Returns whether the exclusion is in place.
pub fn prepare_bar(raw: isize) -> bool {
    make_bar_style(raw);
    set_excluded(raw, true) && affinity(raw) == Some(EXCLUDE)
}
