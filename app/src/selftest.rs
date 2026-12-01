//! Self-test modes, used by the automated checks (no UI interaction needed):
//!
//! `braincue --self-test-bar OUT.json` builds the live bar, then records:
//! the capture flag BEFORE the first show, the foreground window before and
//! after showing the bar, and the bar's styles; then hides it, checks the
//! heal loop stopped, strips the flag while it is hidden, and shows it again
//! (the flag must be back before that show too) — and exits. The integration
//! test (`app/tests/bar_selftest.rs`) asserts on that file.
//!
//! `braincue --self-test-typing OUT.json` builds the main window and the bar on
//! the second monitor, clicks the main window (real input), starts typing mode
//! in the bar and ends it: the focus must come back to the main window
//! (decision 17). Skipped without a second monitor, except on CI.
//!
//! `braincue --self-test-heal OUT.json SCHEDULE SECONDS STRIPS` measures the
//! heal loop's cost and latency on the real bar window (results/M1.md).
//! SCHEDULE is a [`bc_stealth::HealSchedule`] name, or `off` for the
//! baseline with no heal loop.

use crate::state::AppState;
use crate::windows::BAR;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

#[derive(Clone, Debug)]
pub enum SelfTest {
    Bar {
        out: String,
    },
    Typing {
        out: String,
    },
    /// Screenshots of every screen into a folder (results/M2).
    Screens {
        dir: String,
    },
    Heal {
        out: String,
        schedule: String,
        seconds: u64,
        strips: u32,
    },
}

pub fn parse_args() -> Option<SelfTest> {
    let a: Vec<String> = std::env::args().collect();
    let at = |k: &str| a.iter().position(|x| x == k);
    if let Some(i) = at("--self-test-bar") {
        return Some(SelfTest::Bar {
            out: a.get(i + 1).cloned().unwrap_or_else(|| "bar-selftest.json".into()),
        });
    }
    if let Some(i) = at("--self-test-typing") {
        return Some(SelfTest::Typing {
            out: a.get(i + 1).cloned().unwrap_or_else(|| "typing-selftest.json".into()),
        });
    }
    if let Some(i) = at("--self-test-screens") {
        return Some(SelfTest::Screens {
            dir: a.get(i + 1).cloned().unwrap_or_else(|| "screens".into()),
        });
    }
    if let Some(i) = at("--self-test-heal") {
        return Some(SelfTest::Heal {
            out: a.get(i + 1).cloned().unwrap_or_else(|| "heal-selftest.json".into()),
            schedule: a.get(i + 2).cloned().unwrap_or_else(|| "timer-period".into()),
            seconds: a.get(i + 3).and_then(|s| s.parse().ok()).unwrap_or(30),
            strips: a.get(i + 4).and_then(|s| s.parse().ok()).unwrap_or(200),
        });
    }
    None
}

pub fn run(app: AppHandle, t: SelfTest) {
    std::thread::sleep(Duration::from_millis(1500));
    let result = match &t {
        SelfTest::Bar { .. } => bar(&app),
        SelfTest::Typing { .. } => typing(&app),
        SelfTest::Screens { dir } => crate::screens::run(&app, std::path::Path::new(dir)),
        SelfTest::Heal {
            schedule,
            seconds,
            strips,
            ..
        } => heal(&app, schedule, *seconds, *strips),
    };
    let out = match &t {
        SelfTest::Bar { out } | SelfTest::Typing { out } | SelfTest::Heal { out, .. } => out.clone(),
        SelfTest::Screens { dir } => format!("{dir}/screens.json"),
    };
    let _ = std::fs::write(&out, serde_json::to_string_pretty(&result).unwrap_or_default());
    app.exit(0);
}

fn bar_hwnd(app: &AppHandle) -> Option<isize> {
    app.state::<AppState>().bar.lock().unwrap().as_ref().map(|b| b.hwnd)
}

fn healing(app: &AppHandle) -> bool {
    app.state::<AppState>()
        .bar
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|b| b.healer.is_some())
}

fn bar(app: &AppHandle) -> serde_json::Value {
    let Some(raw) = bar_hwnd(app) else {
        return serde_json::json!({ "error": "no bar window" });
    };
    let win = app.get_webview_window(BAR);
    let visible = || win.as_ref().and_then(|w| w.is_visible().ok()).unwrap_or(false);
    // Created hidden: excluded already, no loop yet.
    let visible_before = visible();
    let affinity_at_creation = bc_stealth::affinity(raw);
    let loop_before_first_show = healing(app);
    let fg_before = bc_stealth::foreground();
    let first = crate::bar::show(app);
    std::thread::sleep(Duration::from_millis(600));
    let fg_after = bc_stealth::foreground();
    let visible_after = visible();
    let affinity_after_show = bc_stealth::affinity(raw);
    let loop_while_shown = healing(app);
    let styles = bc_stealth::style_flags(raw);
    // Hide: the loop stops. Strip the flag while hidden; with no loop, nothing
    // restores it — until the next show, which must restore it before showing.
    crate::bar::hide(app);
    std::thread::sleep(Duration::from_millis(300));
    let loop_after_hide = healing(app);
    bc_stealth::set_excluded(raw, false);
    std::thread::sleep(Duration::from_millis(1500));
    let affinity_while_hidden_stopped = bc_stealth::affinity(raw);
    let second = crate::bar::show(app);
    std::thread::sleep(Duration::from_millis(300));
    let visible_after_second = visible();
    let affinity_after_second_show = bc_stealth::affinity(raw);
    crate::bar::hide(app);
    serde_json::json!({
        "visible_before_show": visible_before,
        "affinity_before_show": first.affinity_before_show,
        "affinity_at_creation": affinity_at_creation,
        "loop_before_first_show": loop_before_first_show,
        "loop_running_at_first_show": first.loop_running_before_show,
        "affinity_after_show": affinity_after_show,
        "loop_while_shown": loop_while_shown,
        "foreground_before": fg_before,
        "foreground_after": fg_after,
        "bar_hwnd": raw,
        "visible_after_show": visible_after,
        "styles": styles,
        "loop_after_hide": loop_after_hide,
        "affinity_while_hidden_stopped": affinity_while_hidden_stopped,
        "second_was_visible": second.was_visible,
        "loop_running_at_second_show": second.loop_running_before_show,
        "affinity_before_second_show": second.affinity_before_show,
        "visible_after_second_show": visible_after_second,
        "affinity_after_second_show": affinity_after_second_show,
    })
}

/// Typing with our own main window in front (decision 17).
fn typing(app: &AppHandle) -> serde_json::Value {
    use crate::windows::MAIN;
    let Some(bar) = bar_hwnd(app) else {
        return serde_json::json!({ "error": "no bar window" });
    };
    let Some(main) = app
        .get_webview_window(MAIN)
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize)
    else {
        return serde_json::json!({ "error": "no main window" });
    };
    let on_ci = std::env::var("CI").is_ok();
    if crate::windows::test_monitor(app).is_none() && !on_ci {
        return serde_json::json!({ "skipped": "no second monitor (GUI input stays off screen 1)" });
    }
    crate::bar::show(app);
    std::thread::sleep(Duration::from_millis(800));
    let cursor = input::cursor();
    // A real click in the main window's client area: our process received
    // the last input, so it may hand the foreground around.
    let Some((mx, my)) = input::point_in(main, 300, 200) else {
        return serde_json::json!({ "error": "main window rect" });
    };
    input::click(mx, my);
    std::thread::sleep(Duration::from_millis(400));
    let fg_main_after_click = bc_stealth::foreground() == main;
    // Typing mode as Ask does it: a click on the bar, then begin.
    if let Some((bx, by)) = input::point_in(bar, 400, 30) {
        input::click(bx, by);
    }
    std::thread::sleep(Duration::from_millis(200));
    let begin = bc_stealth::typing::begin(bar);
    let fg_bar_while_typing = bc_stealth::foreground() == bar;
    // The user types for a moment (WebView2 moves its focus in asynchronously).
    std::thread::sleep(Duration::from_millis(1000));
    let end = crate::bar::typing_end(app);
    // Who holds the foreground over the next 600 ms (m = main, b = bar).
    let mut timeline = String::new();
    for _ in 0..30 {
        let f = bc_stealth::foreground();
        timeline.push(if f == main {
            'm'
        } else if f == bar {
            'b'
        } else {
            '?'
        });
        std::thread::sleep(Duration::from_millis(20));
    }
    let fg_main_after_end = bc_stealth::foreground() == main;
    let noactivate_back = bc_stealth::style_flags(bar).contains(&"NOACTIVATE");
    if let Some((x, y)) = cursor {
        input::move_to(x, y);
    }
    crate::bar::hide(app);
    serde_json::json!({
        "fg_main_after_click": fg_main_after_click,
        "begin_ok": begin.ok,
        "fg_bar_while_typing": fg_bar_while_typing,
        "end_focus_ok": end.focus_ok,
        "end_ms": end.ms,
        "fg_main_after_end": fg_main_after_end,
        "noactivate_back": noactivate_back,
        "timeline_20ms": timeline,
        "bounces": bc_stealth::typing::bounces(),
    })
}

/// Real mouse input for the typing self-test (SendInput).
#[cfg(windows)]
mod input {
    use windows::Win32::Foundation::{HWND, POINT, RECT};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
        MOUSEEVENTF_MOVE, MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT, MOUSE_EVENT_FLAGS,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, GetSystemMetrics, GetWindowRect, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN,
    };

    pub fn cursor() -> Option<(i32, i32)> {
        let mut p = POINT::default();
        unsafe { GetCursorPos(&mut p) }.ok().map(|_| (p.x, p.y))
    }

    /// A point `dx, dy` pixels into the window, clamped inside it.
    pub fn point_in(raw: isize, dx: i32, dy: i32) -> Option<(i32, i32)> {
        let mut r = RECT::default();
        unsafe { GetWindowRect(HWND(raw as *mut _), &mut r) }.ok()?;
        Some(((r.left + dx).min(r.right - 4), (r.top + dy).min(r.bottom - 4)))
    }

    fn send(x: i32, y: i32, flags: MOUSE_EVENT_FLAGS) {
        let (vx, vy, vw, vh) = unsafe {
            (
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN).max(2),
                GetSystemMetrics(SM_CYVIRTUALSCREEN).max(2),
            )
        };
        let nx = ((x - vx) as i64 * 65535 / (vw - 1) as i64) as i32;
        let ny = ((y - vy) as i64 * 65535 / (vh - 1) as i64) as i32;
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: nx,
                    dy: ny,
                    mouseData: 0,
                    dwFlags: flags | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        unsafe {
            SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
        }
    }

    pub fn move_to(x: i32, y: i32) {
        send(x, y, MOUSEEVENTF_MOVE);
    }

    pub fn click(x: i32, y: i32) {
        send(x, y, MOUSEEVENTF_MOVE);
        std::thread::sleep(std::time::Duration::from_millis(30));
        send(x, y, MOUSEEVENTF_LEFTDOWN);
        send(x, y, MOUSEEVENTF_LEFTUP);
    }
}

#[cfg(not(windows))]
mod input {
    pub fn cursor() -> Option<(i32, i32)> {
        None
    }
    pub fn point_in(_: isize, _: i32, _: i32) -> Option<(i32, i32)> {
        None
    }
    pub fn move_to(_: i32, _: i32) {}
    pub fn click(_: i32, _: i32) {}
}

/// Idle cost and heal latency of one schedule, on the real (shown) bar.
fn heal(app: &AppHandle, schedule: &str, seconds: u64, strips: u32) -> serde_json::Value {
    let Some(raw) = bar_hwnd(app) else {
        return serde_json::json!({ "error": "no bar window" });
    };
    let state = app.state::<AppState>();
    // "off" is the baseline: the bar shown with no healer at all, so the
    // loop's own cost is the difference.
    let sched = match schedule {
        "off" => None,
        s => match bc_stealth::HealSchedule::parse(s) {
            Some(v) => Some(v),
            None => return serde_json::json!({ "error": format!("unknown schedule {schedule}") }),
        },
    };
    // Only the healer under test runs (the app's starts on a bar show).
    if let Some(b) = state.bar.lock().unwrap().as_mut() {
        if let Some(h) = b.healer.take() {
            h.stop();
        }
    }
    std::thread::sleep(Duration::from_millis(100));
    bc_stealth::show(raw);
    // The system timer resolution with no healer running (other apps may
    // already have raised it), then with the one under test.
    let res_before = timer_resolution_ms();
    let healer = sched.map(|s| bc_stealth::Healer::start(raw, s, |_| {}));
    std::thread::sleep(Duration::from_millis(500));
    let wakeups_now = || {
        healer
            .as_ref()
            .map(|h| h.wakeups.load(std::sync::atomic::Ordering::Relaxed))
            .unwrap_or(0)
    };
    // Idle: the bar shown, nothing stripping it.
    let cpu0 = process_cpu_ms();
    let cyc0 = process_cycles();
    let w0 = wakeups_now();
    let t0 = Instant::now();
    std::thread::sleep(Duration::from_secs(seconds));
    let wall = t0.elapsed().as_secs_f64() * 1000.0;
    let cpu = process_cpu_ms() - cpu0;
    let cycles = process_cycles() - cyc0;
    let wakeups = wakeups_now() - w0;
    let res_during = timer_resolution_ms();
    // Latency: self-strip bench.
    let mut lat = match &healer {
        Some(h) => {
            let lat = bc_stealth::heal::bench(raw, h, strips, 120);
            h.stop();
            lat
        }
        None => Vec::new(),
    };
    lat.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let q = |p: f64| {
        if lat.is_empty() {
            None
        } else {
            Some(lat[((lat.len() as f64 - 1.0) * p).round() as usize])
        }
    };
    serde_json::json!({
        "schedule": schedule,
        "idle_seconds": wall / 1000.0,
        "process_cpu_ms": cpu,
        "process_cpu_percent_of_one_core": cpu / wall * 100.0,
        "process_mcycles_per_s": cycles as f64 / 1e6 / (wall / 1000.0),
        "heal_wakeups_per_s": wakeups as f64 / (wall / 1000.0),
        "system_timer_resolution_ms_before": res_before,
        "system_timer_resolution_ms_during": res_during,
        "strips": strips,
        "healed": lat.len(),
        "heal_p50_ms": q(0.5),
        "heal_p95_ms": q(0.95),
        "heal_max_ms": lat.last(),
    })
}

#[cfg(windows)]
fn process_cpu_ms() -> f64 {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let (mut c, mut e, mut k, mut u) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    unsafe {
        let _ = GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u);
    }
    let ft = |f: FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 10_000.0;
    ft(k) + ft(u)
}

/// CPU cycles this process has used (QueryProcessCycleTime): exact, unlike
/// GetProcessTimes, which samples once per scheduler tick and misses short
/// wake-ups.
#[cfg(windows)]
fn process_cycles() -> u64 {
    use windows::Win32::System::Threading::GetCurrentProcess;
    use windows::Win32::System::WindowsProgramming::QueryProcessCycleTime;
    let mut c = 0u64;
    unsafe {
        let _ = QueryProcessCycleTime(GetCurrentProcess(), &mut c);
    }
    c
}

/// The system-wide timer resolution right now (ntdll NtQueryTimerResolution),
/// in ms — what timeBeginPeriod(1) changes for every process.
#[cfg(windows)]
fn timer_resolution_ms() -> Option<f64> {
    use windows::core::s;
    use windows::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
    type Query = unsafe extern "system" fn(*mut u32, *mut u32, *mut u32) -> i32;
    unsafe {
        let ntdll = GetModuleHandleA(s!("ntdll.dll")).ok()?;
        let f = GetProcAddress(ntdll, s!("NtQueryTimerResolution"))?;
        let q: Query = std::mem::transmute(f);
        let (mut min, mut max, mut cur) = (0u32, 0u32, 0u32);
        if q(&mut min, &mut max, &mut cur) == 0 {
            Some(cur as f64 / 10_000.0)
        } else {
            None
        }
    }
}

#[cfg(not(windows))]
fn process_cpu_ms() -> f64 {
    0.0
}
#[cfg(not(windows))]
fn process_cycles() -> u64 {
    0
}
#[cfg(not(windows))]
fn timer_resolution_ms() -> Option<f64> {
    None
}
