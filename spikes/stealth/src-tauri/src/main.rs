//! BrainCue 3 — M0 stealth spike (PLAN §6 M0).
//!
//! One frameless, always-on-top live-bar window with static text, hidden from
//! screen capture, absent from the taskbar and Alt-Tab, and never taking
//! focus. Everything else here exists to TEST that:
//!
//! ```text
//! bc-stealth-spike --variant transparent|alpha|opaque   the bar's look (PM: three variants)
//!                  --no-protect                          an identical, capturable CONTROL window
//!                  --no-heal                             set the flag once, never re-apply it
//!                  --stage                               a normal "call window" stand-in (takes focus)
//!                  --x --y --w --h                       physical pixels (monitor 2 is x >= 1920)
//!                  --alpha 0..255                        whole-window opacity for --variant alpha
//!                  --click-through                       mouse passes through the bar
//!                  --churn MS                            show/hide/move/resize/opacity every MS
//!                  --bench-heal N                        strip the flag N times, time each heal
//!                  --label TEXT  --log FILE.jsonl
//! ```
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod stealth;

use std::fs::OpenOptions;
use std::io::Write;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use tauri::{WebviewUrl, WebviewWindowBuilder};

#[derive(Clone, Debug)]
struct Cfg {
    variant: String,
    protect: bool,
    heal: bool,
    stage: bool,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    alpha: u8,
    click_through: bool,
    churn_ms: u64,
    bench: u32,
    label: String,
    log: Option<String>,
    /// Real controls in the bar (select, custom dropdown, tooltip, input, drag region).
    interactive: bool,
    /// Marker colour: "magenta" (default) or "yellow" (controls in user sessions).
    marker: String,
    /// "off" suppresses the web view's default right-click menu.
    ctx: String,
    /// Rapid programmatic moves per second (stress), 0 = off.
    stress_hz: u32,
    /// Focus fixes under test: "ma", "child", "restore", comma-separated.
    fix: String,
    /// WebView2 data folder for this window (its own browser process).
    data_dir: Option<String>,
}

impl Cfg {
    fn parse() -> Cfg {
        let mut c = Cfg {
            variant: "transparent".into(),
            protect: true,
            heal: true,
            stage: false,
            x: 2380,
            y: 40,
            w: 520,
            h: 56,
            alpha: 217,
            click_through: false,
            churn_ms: 0,
            bench: 0,
            label: "bar".into(),
            log: None,
            interactive: false,
            marker: "magenta".into(),
            ctx: "on".into(),
            stress_hz: 0,
            fix: String::new(),
            data_dir: None,
        };
        let a: Vec<String> = std::env::args().skip(1).collect();
        let mut i = 0;
        let val = |i: &mut usize| -> String {
            *i += 1;
            a.get(*i).cloned().unwrap_or_default()
        };
        while i < a.len() {
            match a[i].as_str() {
                "--variant" => c.variant = val(&mut i),
                "--no-protect" => c.protect = false,
                "--no-heal" => c.heal = false,
                "--stage" => c.stage = true,
                "--x" => c.x = val(&mut i).parse().unwrap_or(c.x),
                "--y" => c.y = val(&mut i).parse().unwrap_or(c.y),
                "--w" => c.w = val(&mut i).parse().unwrap_or(c.w),
                "--h" => c.h = val(&mut i).parse().unwrap_or(c.h),
                "--alpha" => c.alpha = val(&mut i).parse().unwrap_or(c.alpha),
                "--click-through" => c.click_through = true,
                "--churn" => c.churn_ms = val(&mut i).parse().unwrap_or(0),
                "--bench-heal" => c.bench = val(&mut i).parse().unwrap_or(0),
                "--label" => c.label = val(&mut i),
                "--log" => c.log = Some(val(&mut i)),
                "--interactive" => c.interactive = true,
                "--marker" => c.marker = val(&mut i),
                "--ctx" => c.ctx = val(&mut i),
                "--stress" => c.stress_hz = val(&mut i).parse().unwrap_or(0),
                "--fix" => c.fix = val(&mut i),
                "--data-dir" => c.data_dir = Some(val(&mut i)),
                _ => {}
            }
            i += 1;
        }
        c
    }
}

// ---- Ask typing mode (PM decision: an explicit mode, no keyboard hook) ------
// A click on Ask takes the focus ON PURPOSE; Enter/Esc gives it back to the
// exact window that had it. Timed both ways.
// Typing-mode state lives in stealth::focus::TYPING (the bar's window procedure ends it on deactivation).
static APP_LOG: std::sync::OnceLock<mpsc::Sender<Value>> = std::sync::OnceLock::new();

#[cfg(windows)]
#[tauri::command]
fn ask_focus(window: tauri::WebviewWindow) {
    use windows::Win32::UI::WindowsAndMessaging::*;
    let Ok(h) = window.hwnd() else { return };
    let bar = stealth::hwnd(h.0 as isize);
    let mut prev_slot = stealth::focus::TYPING.lock().unwrap();
    if prev_slot.is_some() {
        return;
    }
    // Path 1 (the one that works): the hook let the Ask click through, after
    // recording who had the focus. The click itself activates the bar.
    let passed = stealth::hook::ASK_PREV.swap(0, std::sync::atomic::Ordering::Relaxed);
    if passed != 0 {
        let at = stealth::hook::ASK_AT.lock().ok().and_then(|mut t| t.take());
        unsafe {
            let mut waited = 0;
            while GetForegroundWindow() != bar && waited < 200 {
                std::thread::sleep(Duration::from_millis(1));
                waited += 1;
            }
            *prev_slot = Some(passed);
            if let Some(l) = APP_LOG.get() {
                let _ = l.send(json!({ "ev": "typing-take", "path": "click let through", "foreground_now_bar": GetForegroundWindow() == bar,
                    "ms_since_click": at.map(|t| t.elapsed().as_secs_f64() * 1000.0), "prev_hwnd": passed }));
            }
        }
        return;
    }
    // Path 2 (measured to FAIL after a swallowed click): ask Windows for the foreground.
    let t = Instant::now();
    unsafe {
        let prev = GetForegroundWindow();
        let ex = GetWindowLongPtrW(bar, GWL_EXSTYLE);
        SetWindowLongPtrW(bar, GWL_EXSTYLE, ex & !(WS_EX_NOACTIVATE.0 as isize));
        let ok = SetForegroundWindow(bar).as_bool();
        let _ = window.set_focus();
        let mut waited = 0;
        while GetForegroundWindow() != bar && waited < 200 {
            std::thread::sleep(Duration::from_millis(1));
            waited += 1;
        }
        *prev_slot = Some(prev.0 as isize);
        if let Some(l) = APP_LOG.get() {
            let _ = l.send(json!({ "ev": "typing-take", "set_foreground_ok": ok, "foreground_now_bar": GetForegroundWindow() == bar, "ms": t.elapsed().as_secs_f64() * 1000.0, "prev_hwnd": prev.0 as isize }));
        }
    }
}

#[cfg(windows)]
#[tauri::command]
fn ask_done(window: tauri::WebviewWindow, key: String, text: String) {
    use windows::Win32::UI::WindowsAndMessaging::*;
    let Ok(h) = window.hwnd() else { return };
    let bar = stealth::hwnd(h.0 as isize);
    let Some(prev) = stealth::focus::TYPING.lock().unwrap().take() else { return };
    let prev = stealth::hwnd(prev);
    let t = Instant::now();
    unsafe {
        let ex = GetWindowLongPtrW(bar, GWL_EXSTYLE);
        SetWindowLongPtrW(bar, GWL_EXSTYLE, ex | WS_EX_NOACTIVATE.0 as isize);
        let ok = SetForegroundWindow(prev).as_bool();
        let mut waited = 0;
        while GetForegroundWindow() != prev && waited < 200 {
            std::thread::sleep(Duration::from_millis(1));
            waited += 1;
        }
        if let Some(l) = APP_LOG.get() {
            let _ = l.send(json!({ "ev": "typing-give-back", "set_foreground_ok": ok, "foreground_is_prev": GetForegroundWindow() == prev, "ms": t.elapsed().as_secs_f64() * 1000.0, "key": key, "text": text }));
        }
    }
}

#[cfg(not(windows))]
#[tauri::command]
fn ask_focus() {}
#[cfg(not(windows))]
#[tauri::command]
fn ask_done(_key: String, _text: String) {}

fn epoch_ms() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}

/// A log line goes through one writer thread; nothing time-critical waits on I/O.
fn start_logger(path: Option<String>) -> mpsc::Sender<Value> {
    let (tx, rx) = mpsc::channel::<Value>();
    std::thread::spawn(move || {
        let mut f = path.and_then(|p| OpenOptions::new().create(true).append(true).open(p).ok());
        for mut v in rx {
            if let Some(o) = v.as_object_mut() {
                o.insert("epoch_ms".into(), json!(epoch_ms()));
            }
            let line = v.to_string();
            match f.as_mut() {
                Some(f) => {
                    let _ = writeln!(f, "{line}");
                    let _ = f.flush();
                }
                None => println!("{line}"),
            }
        }
    });
    tx
}

fn query(c: &Cfg) -> String {
    let enc = |s: &str| s.replace('%', "%25").replace(' ', "%20").replace('&', "%26").replace('#', "%23");
    format!(
        "index.html?variant={}&protect={}&stage={}&label={}&interactive={}&ctx={}&marker={}",
        enc(&c.variant),
        c.protect as u8,
        c.stage as u8,
        enc(&c.label),
        c.interactive as u8,
        enc(&c.ctx),
        enc(&c.marker)
    )
}

fn main() {
    let cfg = Cfg::parse();
    let log = start_logger(cfg.log.clone());
    let t0 = Instant::now();
    let _ = log.send(json!({ "ev": "start", "cfg": format!("{cfg:?}"), "pid": std::process::id() }));

    let c = cfg.clone();
    let lg = log.clone();
    let _ = APP_LOG.set(log.clone());
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![ask_focus, ask_done])
        .setup(move |app| {
            // Title: the probe finds spike windows by this prefix. A tool
            // window's title is never shown anywhere (no taskbar, no Alt-Tab).
            let title = if c.stage {
                "BC-SPIKE call window".to_string()
            } else {
                format!("BC-SPIKE {} {}", c.label, if c.protect { "protected" } else { "control" })
            };
            let transparent = c.variant == "transparent" && !c.stage;
            let mut builder = WebviewWindowBuilder::new(app, "bar", WebviewUrl::App(query(&c).into()));
            // Its own WebView2 data folder = its own browser process (PM
            // follow-up 1, decision 15): a bar must never share one with the
            // window that has the focus (the M0 test artefact).
            if let Some(d) = &c.data_dir {
                builder = builder.data_directory(std::path::PathBuf::from(d));
            }
            let win = builder
                .title(&title)
                .decorations(c.stage)
                .transparent(transparent)
                .always_on_top(!c.stage)
                .skip_taskbar(!c.stage)
                .focused(false)
                .shadow(false)
                .resizable(c.stage)
                .visible(false)
                .inner_size(c.w as f64, c.h as f64)
                .position(c.x as f64, c.y as f64)
                .build()?;

            #[cfg(windows)]
            {
                let w3 = win.clone();
                let _ = stealth::focus::ON_TYPING_END.set(Box::new(move || {
                    let _ = w3.eval("document.activeElement && document.activeElement.blur()");
                }));
            }
            // Record which WebView2 browser process this window got (harness guard).
            {
                let lg2 = lg.clone();
                let dd = c.data_dir.clone();
                let _ = win.with_webview(move |w| unsafe {
                    #[cfg(windows)]
                    {
                        let mut pid = 0u32;
                        if let Ok(core) = w.controller().CoreWebView2() {
                            let _ = core.BrowserProcessId(&mut pid);
                        }
                        let _ = lg2.send(json!({ "ev": "webview2", "browser_pid": pid, "data_dir": dd, "host_pid": std::process::id() }));
                    }
                });
            }
            #[cfg(windows)]
            {
                let raw = win.hwnd()?.0 as isize;
                setup_windows(raw, &c, t0, lg.clone());
                if !c.stage && c.fix.split(',').any(|f| f == "hookpoll") {
                    // Option (b): the hook exists only while the pointer is near the bar.
                    let w2 = win.clone();
                    let args: Vec<String> = std::env::args().collect();
                    let arg = |k: &str, d: i64| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(d);
                    let (poll, margin) = (arg("--poll", 2) as u32, arg("--margin", 24) as i32);
                    stealth::hook::install_polled(raw, Box::new(move |js: String| {
                        let _ = w2.eval(&js);
                    }), poll, margin, lg.clone());
                    let _ = lg.send(json!({ "ev": "mouse-hook", "mode": "polled", "poll_ms": poll, "margin": margin }));
                } else if !c.stage && c.fix.split(',').any(|f| f == "hook") {
                    // Clicks on the bar never reach a window; they are replayed
                    // into the page (see stealth::hook).
                    let w2 = win.clone();
                    let ok = stealth::hook::install(raw, Box::new(move |js: String| {
                        let _ = w2.eval(&js);
                    }));
                    let _ = lg.send(json!({ "ev": "mouse-hook", "installed": ok }));
                }
            }
            #[cfg(not(windows))]
            {
                let _ = (&win, &lg, t0);
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("tauri runtime");
}

#[cfg(windows)]
fn setup_windows(raw: isize, c: &Cfg, t0: Instant, log: mpsc::Sender<Value>) {
    use stealth::*;

    // Exact physical geometry (monitor 2 may differ in scale from monitor 1).
    place(raw, c.x, c.y, c.w, c.h);

    if c.stage {
        // The call stand-in: an ordinary window (taskbar, Alt-Tab, focusable).
        // Shown WITHOUT activation so a test run never takes focus from the
        // user's screen; the focus steps click into it on purpose.
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(
                hwnd(raw),
                windows::Win32::UI::WindowsAndMessaging::SW_SHOWNOACTIVATE,
            );
        }
        let _ = log.send(json!({ "ev": "ready", "hwnd": raw, "stage": true }));
        return;
    }

    make_bar_style(raw);
    // Focus: log every activation; apply the fixes under test (setup runs on
    // the window's UI thread, which subclassing requires).
    let fixes = stealth::focus::parse(&c.fix);
    stealth::focus::install(raw, fixes, t0, log.clone());
    stealth::focus::watch_children(raw);
    let _ = log.send(json!({ "ev": "focus-fixes", "fix": c.fix, "bits": fixes }));
    if c.variant == "alpha" {
        let ok = set_window_alpha(raw, c.alpha);
        let _ = log.send(json!({ "ev": "alpha", "value": c.alpha, "ok": ok }));
    }
    if c.click_through {
        set_click_through(raw, true);
    }
    // Protect BEFORE the first show, so no frame is ever capturable.
    let set_ok = if c.protect { set_excluded(raw, true) } else { true };
    show_no_activate(raw);
    let _ = log.send(json!({
        "ev": "ready", "hwnd": raw, "protect": c.protect, "set_ok": set_ok,
        "affinity": affinity(raw), "ex_style": ex_style_flags(raw),
    }));

    // Heal events → log.
    let (htx, hrx) = mpsc::channel::<HealEvent>();
    {
        let log = log.clone();
        std::thread::spawn(move || {
            for e in hrx {
                match e {
                    HealEvent::Healed { n, at_ms, prev, restore_us, ok } => {
                        let _ = log.send(json!({ "ev": "heal", "n": n, "t_ms": at_ms, "prev": prev, "restore_us": restore_us, "ok": ok }));
                    }
                }
            }
        });
    }
    let healer = if c.protect && c.heal { Some(stealth::Healer::start(raw, t0, htx)) } else { None };

    if c.bench > 0 {
        if let Some(h) = &healer {
            let (n, last, log) = (c.bench, h.last_heal_us.clone(), log.clone());
            std::thread::spawn(move || bench_heal(raw, n, t0, last, log));
        }
    }
    if c.churn_ms > 0 {
        let (cc, log) = (c.clone(), log.clone());
        std::thread::spawn(move || churn(raw, cc, log));
    }
    if c.stress_hz > 0 {
        let (cc, log) = (c.clone(), log.clone());
        std::thread::spawn(move || stress(raw, cc, log));
    }
}

/// Stress (M0 "interaction and drag"): >= `stress_hz` programmatic moves a
/// second, mixed with resizes (every 10th step: the answer dropping down and
/// back) and hide/show (every 60th), until the process is stopped.
#[cfg(windows)]
fn stress(raw: isize, c: Cfg, log: mpsc::Sender<Value>) {
    use stealth::*;
    std::thread::sleep(Duration::from_millis(1500));
    let period = Duration::from_secs_f64(1.0 / c.stress_hz as f64);
    let (mut n, mut sec_n, mut resizes, mut hides) = (0u64, 0u64, 0u64, 0u64);
    let mut sec = Instant::now();
    let mut next = Instant::now();
    let mut tall = false;
    let mut applied_before = stealth::focus::WINDOWPOS_CHANGED.load(std::sync::atomic::Ordering::Relaxed);
    loop {
        let a = n as f64 * 0.11;
        let (dx, dy) = ((a.cos() * 60.0) as i32 + 60, (a.sin() * 40.0) as i32 + 40);
        if n % 10 == 5 {
            tall = !tall;
            resizes += 1;
        }
        let h = if tall { c.h + 200 } else { c.h };
        place_async(raw, c.x + dx, c.y + dy, c.w, h);
        if n % 60 == 30 {
            hide(raw);
            ensure_excluded(raw);
            show_no_activate(raw);
            hides += 1;
        }
        n += 1;
        sec_n += 1;
        if sec.elapsed() >= Duration::from_secs(1) {
            let applied = stealth::focus::WINDOWPOS_CHANGED.load(std::sync::atomic::Ordering::Relaxed);
            let _ = log.send(json!({ "ev": "stress", "moves_last_s": sec_n, "applied_last_s": applied - applied_before, "total": n, "resizes": resizes, "hide_shows": hides, "affinity": affinity(raw) }));
            applied_before = applied;
            sec_n = 0;
            sec = Instant::now();
        }
        next += period;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else {
            next = now;
        }
    }
}

/// The deterministic self-strip bench (2.x `healbench3`): clear the flag,
/// then time how long until the heal loop restores it. No external tool needed.
#[cfg(windows)]
fn bench_heal(raw: isize, n: u32, t0: Instant, last: std::sync::Arc<std::sync::atomic::AtomicU64>, log: mpsc::Sender<Value>) {
    use std::sync::atomic::Ordering;
    std::thread::sleep(Duration::from_millis(1500));
    let mut lat = Vec::new();
    for i in 0..n {
        std::thread::sleep(Duration::from_millis(250));
        let before = last.load(Ordering::Acquire);
        let t_strip = Instant::now();
        let stripped = stealth::set_excluded(raw, false);
        let deadline = t_strip + Duration::from_millis(500);
        let mut healed = None;
        while Instant::now() < deadline {
            let l = last.load(Ordering::Acquire);
            if l != before {
                let strip_us = t_strip.duration_since(t0).as_micros() as u64;
                healed = Some((l.saturating_sub(strip_us)) as f64 / 1000.0);
                break;
            }
            std::thread::yield_now();
        }
        if let Some(ms) = healed {
            lat.push(ms);
        }
        let _ = log.send(json!({ "ev": "bench", "i": i, "stripped": stripped, "heal_ms": healed }));
    }
    lat.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let q = |p: f64| if lat.is_empty() { None } else { Some(lat[((lat.len() as f64 - 1.0) * p).round() as usize]) };
    let _ = log.send(json!({
        "ev": "bench-summary", "n": n, "healed": lat.len(),
        "p50_ms": q(0.5), "p95_ms": q(0.95), "max_ms": lat.last(),
        "mean_ms": if lat.is_empty() { None } else { Some(lat.iter().sum::<f64>() / lat.len() as f64) },
    }));
}

/// Everything 2.x saw flicker around, on a loop: hide/show, move, grow for the
/// drop-down answer and shrink back, opacity changes, top-most re-assert.
#[cfg(windows)]
fn churn(raw: isize, c: Cfg, log: mpsc::Sender<Value>) {
    use stealth::*;
    std::thread::sleep(Duration::from_millis(2000));
    let steps = ["hide", "show", "move", "move-back", "grow", "shrink", "opacity-low", "opacity-back", "topmost"];
    let mut i = 0usize;
    loop {
        let step = steps[i % steps.len()];
        // What the OS says just before the step (a hide clears it; see ensure_excluded).
        let before = affinity(raw);
        match step {
            "hide" => hide(raw),
            "show" => {
                if c.protect {
                    ensure_excluded(raw);
                }
                show_no_activate(raw)
            }
            "move" => place(raw, c.x + 60, c.y + 20, c.w, c.h),
            "move-back" => place(raw, c.x, c.y, c.w, c.h),
            "grow" => place(raw, c.x, c.y, c.w, c.h + 200),
            "shrink" => place(raw, c.x, c.y, c.w, c.h),
            "opacity-low" if c.variant == "alpha" => {
                set_window_alpha(raw, 140);
            }
            "opacity-back" if c.variant == "alpha" => {
                set_window_alpha(raw, c.alpha);
            }
            "topmost" => {
                if c.protect {
                    ensure_excluded(raw);
                }
                show_no_activate(raw)
            }
            _ => {}
        }
        let _ = log.send(json!({ "ev": "churn", "step": step, "affinity_before": before, "affinity_after": affinity(raw) }));
        i += 1;
        std::thread::sleep(Duration::from_millis(c.churn_ms));
    }
}
