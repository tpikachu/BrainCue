//! Self-test modes, used by the automated checks (no UI interaction needed):
//!
//! `braincue --self-test-bar OUT.json` builds the live bar, then records:
//! the capture flag BEFORE the first show, the foreground window before and
//! after showing the bar, and the bar's styles — and exits. The integration
//! test (`app/tests/bar_selftest.rs`) asserts on that file.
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
        SelfTest::Heal {
            schedule,
            seconds,
            strips,
            ..
        } => heal(&app, schedule, *seconds, *strips),
    };
    let out = match &t {
        SelfTest::Bar { out } | SelfTest::Heal { out, .. } => out.clone(),
    };
    let _ = std::fs::write(&out, serde_json::to_string_pretty(&result).unwrap_or_default());
    app.exit(0);
}

fn bar_hwnd(app: &AppHandle) -> Option<isize> {
    app.state::<AppState>().bar.lock().unwrap().as_ref().map(|b| b.hwnd)
}

fn bar(app: &AppHandle) -> serde_json::Value {
    let Some(raw) = bar_hwnd(app) else {
        return serde_json::json!({ "error": "no bar window" });
    };
    let win = app.get_webview_window(BAR);
    let visible_before = win.as_ref().and_then(|w| w.is_visible().ok()).unwrap_or(true);
    let affinity_before_show = bc_stealth::affinity(raw);
    let fg_before = bc_stealth::foreground();
    bc_stealth::show(raw);
    std::thread::sleep(Duration::from_millis(600));
    let fg_after = bc_stealth::foreground();
    let visible_after = win.as_ref().and_then(|w| w.is_visible().ok()).unwrap_or(false);
    serde_json::json!({
        "visible_before_show": visible_before,
        "affinity_before_show": affinity_before_show,
        "affinity_after_show": bc_stealth::affinity(raw),
        "foreground_before": fg_before,
        "foreground_after": fg_after,
        "bar_hwnd": raw,
        "visible_after_show": visible_after,
        "styles": bc_stealth::style_flags(raw),
    })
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
    // Replace the app's healer with the one under test.
    if let Some(b) = state.bar.lock().unwrap().as_ref() {
        b.healer.stop();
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
