//! M0 prototype (PM decision, option (a)): the live bar hosting WebView2 in
//! COMPOSITION (visual) mode, outside Tauri/wry.
//!
//! Why: with Tauri's windowed WebView2, a click on the bar activates it —
//! WebView2's own input window (in msedgewebview2.exe) decides that, so
//! WS_EX_NOACTIVATE on our window does not help. In composition mode WebView2
//! has no input window: OUR window (non-activating) receives the mouse and
//! forwards it with `SendMouseInput`; the page is drawn through
//! DirectComposition.
//!
//! What this prototype checks (PM pass criteria):
//!   1. no activation on clicks, the drag area, an open custom dropdown;
//!   2. drag by real input moves the bar with SWP_NOACTIVATE;
//!   3. the window and any pop-up keep the capture flag;
//!   4. an explicit typing mode: focus taken on purpose, given back on
//!      Enter/Esc to the exact previous window — timed;
//!   5. page <-> host message round trip over WebView2's own postMessage.
//!
//! ```text
//! bc-compose-bar --x 2000 --y 40 --w 560 --h 220 --variant opaque|transparent
//!                [--no-protect] --ui <folder with index.html> --log FILE.jsonl
//! ```

use std::cell::RefCell;
use std::ffi::c_void;
use std::fs::OpenOptions;
use std::io::Write;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    CreateCoreWebView2CompositionControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    CursorChangedEventHandler, WebMessageReceivedEventHandler,
};
use windows::core::{w, Interface, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice2, IDCompositionDesktopDevice, IDCompositionTarget, IDCompositionVisual2,
};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::Media::timeBeginPeriod;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::Sleep;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::*;

const DRAG: (i32, i32, i32, i32) = (8, 8, 104, 48); // ui/index.html `.drag`, client px
const EXCLUDE: u32 = 0x11;
const WM_MOUSELEAVE: u32 = 0x02A3;

fn epoch_ms() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}

struct Cfg {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    variant: String,
    protect: bool,
    ui: String,
    log: Option<String>,
}

fn parse() -> Cfg {
    let a: Vec<String> = std::env::args().collect();
    let get = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    Cfg {
        x: get("--x").and_then(|v| v.parse().ok()).unwrap_or(2000),
        y: get("--y").and_then(|v| v.parse().ok()).unwrap_or(40),
        w: get("--w").and_then(|v| v.parse().ok()).unwrap_or(560),
        h: get("--h").and_then(|v| v.parse().ok()).unwrap_or(220),
        variant: get("--variant").unwrap_or_else(|| "opaque".into()),
        protect: !a.iter().any(|x| x == "--no-protect"),
        ui: get("--ui").unwrap_or_else(|| "ui".into()),
        log: get("--log"),
    }
}

/// Everything the window procedure needs (UI thread only).
struct State {
    hwnd: HWND,
    comp: ICoreWebView2CompositionController,
    controller: ICoreWebView2Controller,
    webview: ICoreWebView2,
    _device: IDCompositionDesktopDevice,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual2,
    log: mpsc::Sender<Value>,
    t0: Instant,
    /// (cursor at press, window origin at press, moves) while dragging.
    drag: Option<(POINT, POINT, u32, Instant)>,
    capture: bool,
    tracking: bool,
    /// Typing mode: the window that had the foreground before we took it.
    typing_prev: Option<HWND>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn log_line(tx: &mpsc::Sender<Value>, t0: Instant, mut v: Value) {
    if let Some(o) = v.as_object_mut() {
        o.insert("t_ms".into(), json!(t0.elapsed().as_secs_f64() * 1000.0));
    }
    let _ = tx.send(v);
}

fn start_logger(path: Option<String>) -> mpsc::Sender<Value> {
    let (tx, rx) = mpsc::channel::<Value>();
    std::thread::spawn(move || {
        let mut f = path.and_then(|p| OpenOptions::new().create(true).append(true).open(p).ok());
        for mut v in rx {
            if let Some(o) = v.as_object_mut() {
                o.insert("epoch_ms".into(), json!(epoch_ms()));
            }
            match f.as_mut() {
                Some(f) => {
                    let _ = writeln!(f, "{v}");
                    let _ = f.flush();
                }
                None => println!("{v}"),
            }
        }
    });
    tx
}

/// The 2.x heal loop (see src-tauri/src/stealth.rs), for this window.
fn start_healer(raw: isize, tx: mpsc::Sender<Value>, t0: Instant) {
    std::thread::spawn(move || unsafe {
        timeBeginPeriod(1);
        let h = HWND(raw as *mut c_void);
        loop {
            let mut v = 0u32;
            if GetWindowDisplayAffinity(h, &mut v).is_ok() && v != EXCLUDE {
                let ok = SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE).is_ok();
                log_line(&tx, t0, json!({ "ev": "heal", "prev": v, "ok": ok }));
            }
            Sleep(1);
        }
    });
}

fn mouse_kind(msg: u32) -> Option<COREWEBVIEW2_MOUSE_EVENT_KIND> {
    Some(match msg {
        WM_MOUSEMOVE => COREWEBVIEW2_MOUSE_EVENT_KIND_MOVE,
        WM_LBUTTONDOWN => COREWEBVIEW2_MOUSE_EVENT_KIND_LEFT_BUTTON_DOWN,
        WM_LBUTTONUP => COREWEBVIEW2_MOUSE_EVENT_KIND_LEFT_BUTTON_UP,
        WM_LBUTTONDBLCLK => COREWEBVIEW2_MOUSE_EVENT_KIND_LEFT_BUTTON_DOUBLE_CLICK,
        WM_RBUTTONDOWN => COREWEBVIEW2_MOUSE_EVENT_KIND_RIGHT_BUTTON_DOWN,
        WM_RBUTTONUP => COREWEBVIEW2_MOUSE_EVENT_KIND_RIGHT_BUTTON_UP,
        WM_RBUTTONDBLCLK => COREWEBVIEW2_MOUSE_EVENT_KIND_RIGHT_BUTTON_DOUBLE_CLICK,
        WM_MBUTTONDOWN => COREWEBVIEW2_MOUSE_EVENT_KIND_MIDDLE_BUTTON_DOWN,
        WM_MBUTTONUP => COREWEBVIEW2_MOUSE_EVENT_KIND_MIDDLE_BUTTON_UP,
        WM_MOUSEWHEEL => COREWEBVIEW2_MOUSE_EVENT_KIND_WHEEL,
        WM_MOUSEHWHEEL => COREWEBVIEW2_MOUSE_EVENT_KIND_HORIZONTAL_WHEEL,
        WM_MOUSELEAVE => COREWEBVIEW2_MOUSE_EVENT_KIND_LEAVE,
        _ => return None,
    })
}

fn lparam_point(lp: LPARAM) -> POINT {
    POINT { x: (lp.0 & 0xffff) as i16 as i32, y: ((lp.0 >> 16) & 0xffff) as i16 as i32 }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        // The whole point: never become the active window on a click.
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_DESTROY => {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        WM_SETCURSOR => {
            let handled = STATE.with(|s| {
                if let Some(st) = s.borrow().as_ref() {
                    let mut c = HCURSOR::default();
                    if st.comp.Cursor(&mut c).is_ok() && !c.is_invalid() {
                        SetCursor(Some(c));
                        return true;
                    }
                }
                false
            });
            if handled && (lp.0 & 0xffff) as u32 == HTCLIENT {
                return LRESULT(1);
            }
        }
        WM_SIZE => {
            STATE.with(|s| {
                if let Some(st) = s.borrow().as_ref() {
                    let mut r = RECT::default();
                    let _ = GetClientRect(hwnd, &mut r);
                    let _ = st.controller.SetBounds(r);
                }
            });
        }
        _ => {}
    }
    if let Some(kind) = mouse_kind(msg) {
        let consumed = STATE.with(|s| {
            let mut b = s.borrow_mut();
            let Some(st) = b.as_mut() else { return false };
            let mut pt = lparam_point(lp);
            if msg == WM_MOUSEWHEEL || msg == WM_MOUSEHWHEEL {
                let _ = ScreenToClient(hwnd, &mut pt); // wheel points are in screen coordinates
            }
            // Drag region: move the window ourselves, never activating it.
            if let Some((c0, w0, n, t)) = st.drag {
                let mut cur = POINT::default();
                let _ = GetCursorPos(&mut cur);
                if msg == WM_MOUSEMOVE {
                    let _ = SetWindowPos(hwnd, None, w0.x + cur.x - c0.x, w0.y + cur.y - c0.y, 0, 0, SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSIZE);
                    st.drag = Some((c0, w0, n + 1, t));
                    return true;
                }
                if msg == WM_LBUTTONUP {
                    let _ = ReleaseCapture();
                    let secs = t.elapsed().as_secs_f64();
                    log_line(&st.log, st.t0, json!({ "ev": "drag", "moves": n, "seconds": secs, "moves_per_s": n as f64 / secs.max(0.001) }));
                    st.drag = None;
                    return true;
                }
            }
            if msg == WM_LBUTTONDOWN && pt.x >= DRAG.0 && pt.x < DRAG.2 && pt.y >= DRAG.1 && pt.y < DRAG.3 {
                let mut cur = POINT::default();
                let _ = GetCursorPos(&mut cur);
                let mut r = RECT::default();
                let _ = GetWindowRect(hwnd, &mut r);
                st.drag = Some((cur, POINT { x: r.left, y: r.top }, 0, Instant::now()));
                SetCapture(hwnd);
                return true;
            }
            // Everything else goes to the page.
            if msg == WM_MOUSEMOVE && !st.tracking {
                let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut tme);
                st.tracking = true;
            }
            if msg == WM_MOUSELEAVE {
                st.tracking = false;
            }
            let down = matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN);
            let up = matches!(msg, WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP);
            if down && !st.capture {
                SetCapture(hwnd);
                st.capture = true;
            }
            if up && st.capture {
                let _ = ReleaseCapture();
                st.capture = false;
            }
            let keys = COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS((wp.0 & 0xffff) as i32);
            let data = if msg == WM_MOUSEWHEEL || msg == WM_MOUSEHWHEEL { ((wp.0 >> 16) & 0xffff) as i16 as u32 } else { 0 };
            let _ = st.comp.SendMouseInput(kind, keys, data, pt);
            true
        });
        if consumed {
            return LRESULT(0);
        }
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

/// Messages from the page (window.chrome.webview.postMessage).
fn on_message(msg: Value) {
    STATE.with(|s| {
        let mut b = s.borrow_mut();
        let Some(st) = b.as_mut() else { return };
        let kind = msg["type"].as_str().unwrap_or("");
        match kind {
            // IPC round trip: answer at once.
            "ping" => unsafe {
                let reply = json!({ "type": "pong", "id": msg["id"], "t": msg["t"] }).to_string();
                let _ = st.webview.PostWebMessageAsJson(&HSTRING::from(reply));
            },
            // Typing mode: take the focus ON PURPOSE (the user clicked Ask).
            "ask-focus" => unsafe {
                if st.typing_prev.is_some() {
                    return;
                }
                let prev = GetForegroundWindow();
                let t = Instant::now();
                let ex = GetWindowLongPtrW(st.hwnd, GWL_EXSTYLE);
                SetWindowLongPtrW(st.hwnd, GWL_EXSTYLE, ex & !(WS_EX_NOACTIVATE.0 as isize));
                let ok = SetForegroundWindow(st.hwnd).as_bool();
                let _ = st.controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
                let mut waited = 0;
                while GetForegroundWindow() != st.hwnd && waited < 200 {
                    Sleep(1);
                    waited += 1;
                }
                let took = GetForegroundWindow() == st.hwnd;
                st.typing_prev = Some(prev);
                log_line(&st.log, st.t0, json!({ "ev": "typing-take", "ok": ok, "foreground_now_bar": took, "ms": t.elapsed().as_secs_f64() * 1000.0, "prev_hwnd": prev.0 as isize }));
                let _ = st.webview.PostWebMessageAsJson(&HSTRING::from(json!({ "type": "focus-granted" }).to_string()));
            },
            // Enter / Esc: give it back to the exact window that had it.
            "ask-done" => unsafe {
                let Some(prev) = st.typing_prev.take() else { return };
                let t = Instant::now();
                let ex = GetWindowLongPtrW(st.hwnd, GWL_EXSTYLE);
                SetWindowLongPtrW(st.hwnd, GWL_EXSTYLE, ex | WS_EX_NOACTIVATE.0 as isize);
                let ok = SetForegroundWindow(prev).as_bool();
                let mut waited = 0;
                while GetForegroundWindow() != prev && waited < 200 {
                    Sleep(1);
                    waited += 1;
                }
                log_line(&st.log, st.t0, json!({
                    "ev": "typing-give-back", "ok": ok, "foreground_is_prev": GetForegroundWindow() == prev,
                    "ms": t.elapsed().as_secs_f64() * 1000.0, "key": msg["key"], "text": msg["text"],
                }));
            },
            _ => log_line(&st.log, st.t0, json!({ "ev": "page", "msg": msg })),
        }
    });
}

fn main() -> windows::core::Result<()> {
    let cfg = parse();
    let t0 = Instant::now();
    let log = start_logger(cfg.log.clone());
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }

    // The bar: a popup tool window that never activates, drawn only through
    // DirectComposition (no redirection bitmap).
    let hwnd = unsafe {
        let hinst = GetModuleHandleW(None)?;
        let class = w!("BCComposeBar");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let title = HSTRING::from(format!("BC-SPIKE compose bar {}", if cfg.protect { "protected" } else { "control" }));
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP,
            class,
            &title,
            WS_POPUP,
            cfg.x,
            cfg.y,
            cfg.w,
            cfg.h,
            None,
            None,
            Some(hinst.into()),
            None,
        )?
    };
    let raw = hwnd.0 as isize;
    let set_ok = if cfg.protect { unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE).is_ok() } } else { true };
    if cfg.protect {
        start_healer(raw, log.clone(), t0);
    }

    // DirectComposition tree the WebView2 draws into.
    let device: IDCompositionDesktopDevice = unsafe { DCompositionCreateDevice2(None)? };
    let target = unsafe { device.CreateTargetForHwnd(hwnd, true)? };
    let visual: IDCompositionVisual2 = unsafe { device.CreateVisual()? };
    unsafe {
        target.SetRoot(&visual)?;
        device.Commit()?;
    }

    // WebView2: environment, then a COMPOSITION controller for our window.
    let user_data = std::env::temp_dir().join("bc-compose-bar-webview2");
    let user_data = HSTRING::from(user_data.to_string_lossy().to_string());
    let (etx, erx) = mpsc::channel();
    CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| unsafe {
            CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &user_data, None, &handler).map_err(webview2_com::Error::WindowsError)
        }),
        Box::new(move |err, env| {
            err?;
            etx.send(env).expect("env");
            Ok(())
        }),
    )
    .expect("environment");
    let env = erx.recv().expect("env").expect("environment");
    let env3: ICoreWebView2Environment3 = env.cast()?;
    let (ctx, crx) = mpsc::channel();
    CreateCoreWebView2CompositionControllerCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| unsafe { env3.CreateCoreWebView2CompositionController(hwnd, &handler).map_err(webview2_com::Error::WindowsError) }),
        Box::new(move |err, c| {
            err?;
            ctx.send(c).expect("controller");
            Ok(())
        }),
    )
    .expect("composition controller");
    let comp = crx.recv().expect("controller").expect("composition controller");
    let controller: ICoreWebView2Controller = comp.cast()?;
    let webview = unsafe { controller.CoreWebView2()? };
    unsafe {
        let mut r = RECT::default();
        let _ = GetClientRect(hwnd, &mut r);
        controller.SetBounds(r)?;
        controller.SetIsVisible(true)?;
        comp.SetRootVisualTarget(&visual)?;
        device.Commit()?;
        if cfg.variant == "transparent" {
            let c2: ICoreWebView2Controller2 = controller.cast()?;
            c2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 0, R: 0, G: 0, B: 0 })?;
        }
        let settings = webview.Settings()?;
        settings.SetAreDefaultContextMenusEnabled(false)?; // PM decision 14
        settings.SetAreDevToolsEnabled(false)?;
        settings.SetIsStatusBarEnabled(false)?;
        let wv3: ICoreWebView2_3 = webview.cast()?;
        wv3.SetVirtualHostNameToFolderMapping(w!("bar.m0"), &HSTRING::from(cfg.ui.clone()), COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_ALLOW)?;
    }

    // Page → host messages.
    let mut token = 0i64;
    unsafe {
        webview.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(|_wv, args| {
                if let Some(args) = args {
                    let mut p = PWSTR::null();
                    if args.WebMessageAsJson(&mut p).is_ok() {
                        let s = webview2_com::take_pwstr(p);
                        if let Ok(v) = serde_json::from_str::<Value>(&s) {
                            on_message(v);
                        }
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        comp.add_CursorChanged(
            &CursorChangedEventHandler::create(Box::new(|_c, _| {
                // WM_SETCURSOR picks up the new cursor on the next move.
                Ok(())
            })),
            &mut token,
        )?;
    }
    let url = format!(
        "https://bar.m0/index.html?interactive=1&host=compose&variant={}&protect={}&label=compose",
        cfg.variant, cfg.protect as u8
    );
    unsafe { webview.Navigate(&HSTRING::from(url))? };

    STATE.with(|s| {
        *s.borrow_mut() = Some(State {
            hwnd,
            comp,
            controller,
            webview,
            _device: device,
            _target: target,
            _visual: visual,
            log: log.clone(),
            t0,
            drag: None,
            capture: false,
            tracking: false,
            typing_prev: None,
        })
    });

    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
    let mut aff = 0u32;
    let _ = unsafe { GetWindowDisplayAffinity(hwnd, &mut aff) };
    log_line(&log, t0, json!({ "ev": "ready", "hwnd": raw, "protect": cfg.protect, "set_ok": set_ok, "affinity": aff, "pid": std::process::id() }));

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    std::thread::sleep(Duration::from_millis(50));
    Ok(())
}
