//! The M0 oracle. A SEPARATE process (like 2.x `scripts/privacy-affinity/probe.js`):
//! the app's own view of its windows is not evidence; the OS's is.
//!
//! Every ~2 ms it reads, for every top-level window titled `BC-SPIKE …`:
//! the real `GetWindowDisplayAffinity`, visibility, extended styles; and the
//! current foreground window. It logs every CHANGE (JSONL) and, at the end,
//! a summary per window: visible time, time visible while NOT excluded from
//! capture (and the longest such stretch), and whether a spike bar ever
//! became the foreground window.
//!
//! ```text
//! bc-stealth-probe --seconds 150 --out probe.jsonl --summary summary.json
//! ```

use std::collections::HashMap;
use std::ffi::c_void;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Media::timeBeginPeriod;
use windows::Win32::System::Threading::Sleep;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetAncestor, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowDisplayAffinity,
    GetWindowLongPtrW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, GA_ROOTOWNER, GWL_EXSTYLE,
    GW_OWNER, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};

const EXCLUDE: u32 = 0x11;

fn epoch_ms() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}

fn title(h: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetWindowTextW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn class(h: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn pid(h: HWND) -> u32 {
    let mut p = 0u32;
    unsafe { GetWindowThreadProcessId(h, Some(&mut p)) };
    p
}

unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> BOOL {
    let v = &mut *(l.0 as *mut Vec<isize>);
    v.push(h.0 as isize);
    BOOL(1)
}

fn spike_windows() -> Vec<(isize, String)> {
    let mut all: Vec<isize> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut all as *mut _ as isize));
    }
    all.into_iter()
        .filter_map(|r| {
            let t = title(HWND(r as *mut c_void));
            t.starts_with("BC-SPIKE").then_some((r, t))
        })
        .collect()
}

#[derive(Default, Clone, PartialEq)]
struct State {
    visible: bool,
    affinity: Option<u32>,
    cloaked: bool,
    ex: isize,
}

#[derive(Default)]
struct Totals {
    title: String,
    visible_ms: f64,
    exposed_ms: f64,
    exposed_samples: u64,
    longest_exposed_ms: f64,
    current_exposed_ms: f64,
    samples: u64,
    ex: isize,
    owner: isize,
    foreground_ms: f64,
}

fn flags(ex: isize) -> Vec<&'static str> {
    let mut v = Vec::new();
    for (bit, n) in [
        (WS_EX_TOOLWINDOW.0, "TOOLWINDOW"),
        (WS_EX_NOACTIVATE.0, "NOACTIVATE"),
        (WS_EX_APPWINDOW.0, "APPWINDOW"),
        (WS_EX_LAYERED.0, "LAYERED"),
        (WS_EX_TRANSPARENT.0, "TRANSPARENT"),
    ] {
        if ex & bit as isize != 0 {
            v.push(n);
        }
    }
    v
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let get = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let seconds: f64 = get("--seconds").and_then(|s| s.parse().ok()).unwrap_or(150.0);
    let out = get("--out").unwrap_or_else(|| "probe.jsonl".into());
    let summary_path = get("--summary").unwrap_or_else(|| "probe-summary.json".into());
    let mut w = BufWriter::new(File::create(&out).expect("out"));
    let mut log = |v: Value| {
        let mut v = v;
        v.as_object_mut().unwrap().insert("epoch_ms".into(), json!(epoch_ms()));
        let _ = writeln!(w, "{v}");
    };

    unsafe {
        timeBeginPeriod(1);
    }
    let t0 = Instant::now();
    let mut last = t0;
    let mut states: HashMap<isize, State> = HashMap::new();
    let mut totals: HashMap<isize, Totals> = HashMap::new();
    let mut last_fg: isize = -1;
    let mut fg_changes: Vec<Value> = Vec::new();
    let mut windows = spike_windows();
    let mut last_enum = t0;
    let mut gaps_over_5ms = 0u64;
    let mut max_gap_ms = 0f64;

    log(json!({ "ev": "probe-start", "seconds": seconds }));
    while t0.elapsed() < Duration::from_secs_f64(seconds) {
        let now = Instant::now();
        let dt = now.duration_since(last).as_secs_f64() * 1000.0;
        last = now;
        if dt > 5.0 {
            gaps_over_5ms += 1;
        }
        max_gap_ms = max_gap_ms.max(dt);
        if now.duration_since(last_enum) > Duration::from_millis(250) {
            windows = spike_windows();
            last_enum = now;
        }
        let fg = unsafe { GetForegroundWindow() }.0 as isize;
        for (r, t) in &windows {
            let h = HWND(*r as *mut c_void);
            let mut aff = 0u32;
            let affinity = unsafe { GetWindowDisplayAffinity(h, &mut aff) }.ok().map(|_| aff);
            let mut cloaked = 0u32;
            let _ = unsafe {
                DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut c_void, 4)
            };
            let s = State {
                visible: unsafe { IsWindowVisible(h) }.as_bool(),
                affinity,
                cloaked: cloaked != 0,
                ex: unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) },
            };
            let tot = totals.entry(*r).or_insert_with(|| Totals {
                title: t.clone(),
                owner: unsafe { GetWindow(h, GW_OWNER) }.map(|o| o.0 as isize).unwrap_or(0),
                ..Default::default()
            });
            tot.samples += 1;
            tot.ex = s.ex;
            let shown = s.visible && !s.cloaked;
            if shown {
                tot.visible_ms += dt;
                if *r == fg {
                    tot.foreground_ms += dt;
                }
                if s.affinity != Some(EXCLUDE) {
                    tot.exposed_ms += dt;
                    tot.exposed_samples += 1;
                    tot.current_exposed_ms += dt;
                    tot.longest_exposed_ms = tot.longest_exposed_ms.max(tot.current_exposed_ms);
                } else {
                    tot.current_exposed_ms = 0.0;
                }
            } else {
                tot.current_exposed_ms = 0.0;
            }
            let prev = states.get(r).cloned();
            if prev.as_ref() != Some(&s) {
                log(json!({
                    "ev": "window", "hwnd": r, "title": t, "t_ms": t0.elapsed().as_secs_f64() * 1000.0,
                    "visible": s.visible, "cloaked": s.cloaked, "affinity": s.affinity, "ex": flags(s.ex),
                }));
                states.insert(*r, s);
            }
        }
        if fg != last_fg {
            let h = HWND(fg as *mut c_void);
            let root_owner = unsafe { GetAncestor(h, GA_ROOTOWNER) }.0 as isize;
            let e = json!({
                "ev": "foreground", "t_ms": t0.elapsed().as_secs_f64() * 1000.0, "hwnd": fg,
                "title": title(h), "class": class(h), "pid": pid(h), "root_owner": root_owner,
                // A live BAR (the call stand-in is a spike window too, but it
                // is meant to have the focus).
                "is_spike": windows.iter().any(|(r, t)| *r == fg && t != "BC-SPIKE call window"),
            });
            log(e.clone());
            fg_changes.push(e);
            last_fg = fg;
        }
        unsafe { Sleep(1) };
    }

    let wins: Vec<Value> = totals
        .iter()
        .map(|(r, t)| {
            let ex = t.ex;
            let tool = ex & WS_EX_TOOLWINDOW.0 as isize != 0;
            let app = ex & WS_EX_APPWINDOW.0 as isize != 0;
            json!({
                "hwnd": r, "title": t.title, "samples": t.samples,
                "visible_ms": t.visible_ms, "exposed_ms": t.exposed_ms, "exposed_samples": t.exposed_samples,
                "longest_exposed_ms": t.longest_exposed_ms, "foreground_ms": t.foreground_ms,
                "ex_style": flags(ex),
                // Shell rules (documented): a visible, unowned window without
                // WS_EX_TOOLWINDOW (or any window with WS_EX_APPWINDOW) gets a
                // taskbar button and an Alt-Tab entry. Confirmed by eye in the
                // user steps; this is the rule, not a screenshot of the taskbar.
                "taskbar_alt_tab_eligible_by_rule": app || (!tool && t.owner == 0),
            })
        })
        .collect();
    let spike_fg: Vec<&Value> = fg_changes.iter().filter(|e| e["is_spike"] == json!(true)).collect();
    let summary = json!({
        "seconds": t0.elapsed().as_secs_f64(),
        "sample_gaps_over_5ms": gaps_over_5ms, "max_sample_gap_ms": max_gap_ms,
        "windows": wins,
        "foreground_changes": fg_changes.len(),
        "foreground_became_spike_window": spike_fg.len(),
        "foreground_spike_events": spike_fg,
    });
    let _ = std::fs::write(&summary_path, serde_json::to_string_pretty(&summary).unwrap());
    println!("{}", serde_json::to_string_pretty(&summary).unwrap());
}
