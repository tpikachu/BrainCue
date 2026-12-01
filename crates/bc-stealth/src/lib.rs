//! The live bar's stealth (PLAN §5 `stealth`), from the M0 spike without its
//! experiments. Windows only; every function is a harmless no-op elsewhere.
//!
//! - **Hidden from capture:** `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`
//!   before the first show, re-checked on every show, and kept applied by an
//!   off-thread heal loop. Hiding a non-layered window clears the flag (M0), and
//!   remote-desktop viewers strip it, so the loop is always on.
//! - **No taskbar, no Alt-Tab:** a tool window, never `WS_EX_APPWINDOW`.
//! - **Never activated by accident:** `WS_EX_NOACTIVATE`; shown, moved and
//!   resized with `SWP_NOACTIVATE`. (The bar also needs its own WebView2 data
//!   folder — decision 15 — which the app sets when it builds the window.)
//! - **Typing mode:** the one deliberate exception. [`typing::begin`] takes the
//!   focus, [`typing::end`] gives it back to the exact window that had it, and
//!   the bar's window procedure ends it if the user goes elsewhere.
//!
//! Window handles cross threads as `isize`: the capture affinity is not
//! thread-affine (2.x and M0 both set it from a worker thread).

pub mod heal;
pub mod typing;
mod win;

pub use heal::{HealEvent, HealSchedule, Healer};
pub use win::*;
