//! M0 input driver: REAL mouse/keyboard input (SendInput), screen 2 only.
//!
//! Runs a JSON script of steps against the spike's windows and logs, after
//! every step: the foreground window (title, pid, whether it is a spike
//! window), and every top-level window of the bar's WHOLE process tree —
//! WebView2 runs in child processes and draws some pop-ups (select lists,
//! context menus, tooltips) as their own windows — each with its real
//! capture affinity. At the end it puts the cursor back and returns the
//! foreground to whatever the user had.
//!
//! ```text
//! bc-stealth-driver script.json --out driver.jsonl
//! ```
//! Steps: {"op":"find","title":"BC-SPIKE call window","as":"stage"}
//!        {"op":"click","target":"bar","dx":160,"dy":28,"button":"left"|"right"}
//!        {"op":"hover","target":"bar","dx":380,"dy":28}
//!        {"op":"drag","target":"bar","dx":40,"dy":20,"by_x":300,"by_y":120,"ms":1500,"steps":90,"hold_ms":0}
//!        {"op":"type","text":"hello"}   {"op":"key","vk":27}
//!        {"op":"wait","ms":1500}       {"op":"snap","label":"select open"}
//!        {"op":"repeat","times":3,"steps":[...]}

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use windows::core::BOOL;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT, MOUSE_EVENT_FLAGS, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindow,
    GetWindowDisplayAffinity, GetWindowLongPtrW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
    IsWindowVisible, SetCursorPos, SetForegroundWindow, GWL_EXSTYLE, GW_OWNER, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST,
};

const SCREEN2_X: i32 = 1920; // every input point must be on screen 2

fn epoch_ms() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}
fn h(r: isize) -> HWND {
    HWND(r as *mut c_void)
}
fn title(w: HWND) -> String {
    let mut b = [0u16; 256];
    let n = unsafe { GetWindowTextW(w, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}
fn class(w: HWND) -> String {
    let mut b = [0u16; 128];
    let n = unsafe { GetClassNameW(w, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}
fn pid_of(w: HWND) -> u32 {
    let mut p = 0u32;
    unsafe { GetWindowThreadProcessId(w, Some(&mut p)) };
    p
}
unsafe extern "system" fn collect(w: HWND, l: LPARAM) -> BOOL {
    (*(l.0 as *mut Vec<isize>)).push(w.0 as isize);
    BOOL(1)
}
fn all_windows() -> Vec<isize> {
    let mut v: Vec<isize> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut v as *mut _ as isize));
    }
    v
}
fn find(title_prefix: &str) -> Option<isize> {
    all_windows().into_iter().find(|r| title(h(*r)).starts_with(title_prefix))
}

/// The process and all its descendants (WebView2 browser, GPU, renderers…).
fn tree(root: u32) -> HashMap<u32, String> {
    let mut parent: Vec<(u32, u32, String)> = Vec::new();
    unsafe {
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            if Process32FirstW(snap, &mut e).is_ok() {
                loop {
                    let name = String::from_utf16_lossy(&e.szExeFile[..e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0)]);
                    parent.push((e.th32ProcessID, e.th32ParentProcessID, name));
                    if Process32NextW(snap, &mut e).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
    }
    let mut set: HashMap<u32, String> = HashMap::new();
    if let Some((_, _, n)) = parent.iter().find(|(p, _, _)| *p == root) {
        set.insert(root, n.clone());
    }
    loop {
        let before = set.len();
        for (p, pp, n) in &parent {
            if set.contains_key(pp) && !set.contains_key(p) {
                set.insert(*p, n.clone());
            }
        }
        if set.len() == before {
            break;
        }
    }
    set
}

fn win_info(r: isize, procs: &HashMap<u32, String>) -> Value {
    let w = h(r);
    let mut rc = RECT::default();
    unsafe {
        let _ = GetWindowRect(w, &mut rc);
    }
    let mut aff = 0u32;
    let affinity = unsafe { GetWindowDisplayAffinity(w, &mut aff) }.ok().map(|_| aff);
    let ex = unsafe { GetWindowLongPtrW(w, GWL_EXSTYLE) };
    let p = pid_of(w);
    let mut flags = Vec::new();
    for (bit, n) in [(WS_EX_TOOLWINDOW.0, "TOOLWINDOW"), (WS_EX_NOACTIVATE.0, "NOACTIVATE"), (WS_EX_LAYERED.0, "LAYERED"), (WS_EX_TOPMOST.0, "TOPMOST")] {
        if ex & bit as isize != 0 {
            flags.push(n);
        }
    }
    json!({
        "hwnd": r, "class": class(w), "title": title(w), "pid": p, "process": procs.get(&p),
        "visible": unsafe { IsWindowVisible(w) }.as_bool(),
        "rect": [rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top],
        "affinity": affinity, "owner": unsafe { GetWindow(w, GW_OWNER) }.map(|o| o.0 as isize).unwrap_or(0),
        "ex": flags,
    })
}

/// Screen 2 as a GDI grab sees it (BitBlt from the screen DC with CAPTUREBLT,
/// so layered windows are included — the classic Print Screen path).
struct Shot {
    px: Vec<u8>, // BGRA, top-down
    x0: i32,
    w: i32,
    h: i32,
}

fn grab_screen2() -> Shot {
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC,
        SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, SRCCOPY,
    };
    let (x0, w, hh) = (SCREEN2_X, 1920, 1080);
    let mut px = vec![0u8; (w * hh * 4) as usize];
    unsafe {
        let sdc = GetDC(None);
        let mdc = CreateCompatibleDC(Some(sdc));
        let bmp = CreateCompatibleBitmap(sdc, w, hh);
        let old = SelectObject(mdc, bmp.into());
        let _ = BitBlt(mdc, 0, 0, w, hh, Some(sdc), x0, 0, SRCCOPY | CAPTUREBLT);
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -hh,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        GetDIBits(mdc, bmp, 0, hh as u32, Some(px.as_mut_ptr() as *mut c_void), &mut bi, DIB_RGB_COLORS);
        SelectObject(mdc, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mdc);
        ReleaseDC(None, sdc);
    }
    Shot { px, x0, w, h: hh }
}

impl Shot {
    /// Pixel counts inside a screen rectangle: marker magenta, bright
    /// (luminance > 200: light menus, tooltip text), and the mean colour.
    fn stats(&self, x: i32, y: i32, w: i32, hgt: i32) -> Value {
        let (mut mag, mut bright, mut n) = (0u64, 0u64, 0u64);
        let (mut sr, mut sg, mut sb) = (0u64, 0u64, 0u64);
        for yy in y.max(0)..(y + hgt).min(self.h) {
            for xx in (x - self.x0).max(0)..(x + w - self.x0).min(self.w) {
                let i = ((yy * self.w + xx) * 4) as usize;
                let (b, g, r) = (self.px[i] as i32, self.px[i + 1] as i32, self.px[i + 2] as i32);
                if r > 150 && b > 150 && g < 110 && (r - b).abs() < 100 {
                    mag += 1;
                }
                if (r * 299 + g * 587 + b * 114) / 1000 > 200 {
                    bright += 1;
                }
                sr += r as u64;
                sg += g as u64;
                sb += b as u64;
                n += 1;
            }
        }
        let m = |s: u64| if n == 0 { 0 } else { s / n };
        json!({ "pixels": n, "magenta": mag, "bright": bright, "mean_rgb": [m(sr), m(sg), m(sb)] })
    }
}

struct Driver {
    out: BufWriter<File>,
    named: HashMap<String, isize>,
    t0: Instant,
    spike_hwnds: HashSet<isize>,
    vx: i32,
    vy: i32,
    vw: i32,
    vh: i32,
    root_pid: u32,
}

impl Driver {
    fn log(&mut self, mut v: Value) {
        let o = v.as_object_mut().unwrap();
        o.insert("t_ms".into(), json!(self.t0.elapsed().as_secs_f64() * 1000.0));
        o.insert("epoch_ms".into(), json!(epoch_ms()));
        let _ = writeln!(self.out, "{v}");
        let _ = self.out.flush();
    }
    fn fg(&self) -> Value {
        let f = unsafe { GetForegroundWindow() };
        let r = f.0 as isize;
        json!({ "hwnd": r, "title": title(f), "class": class(f), "pid": pid_of(f), "is_spike": title(f).starts_with("BC-SPIKE") && title(f) != "BC-SPIKE call window", "is_stage": title(f) == "BC-SPIKE call window" })
    }
    fn point(&self, target: &str, dx: i32, dy: i32) -> (i32, i32) {
        let w = *self.named.get(target).unwrap_or_else(|| panic!("unknown target {target}"));
        let mut p = POINT { x: dx, y: dy };
        unsafe {
            let _ = ClientToScreen(h(w), &mut p);
        }
        assert!(p.x >= SCREEN2_X, "refusing input on screen 1 (x = {})", p.x);
        (p.x, p.y)
    }
    fn mouse(&self, x: i32, y: i32, flags: MOUSE_EVENT_FLAGS) {
        assert!(x >= SCREEN2_X, "refusing input on screen 1");
        let nx = ((x - self.vx) as f64 * 65535.0 / (self.vw - 1) as f64).round() as i32;
        let ny = ((y - self.vy) as f64 * 65535.0 / (self.vh - 1) as f64).round() as i32;
        let i = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT { dx: nx, dy: ny, mouseData: 0, dwFlags: flags | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK | MOUSEEVENTF_MOVE, time: 0, dwExtraInfo: 0 },
            },
        };
        unsafe { SendInput(&[i], std::mem::size_of::<INPUT>() as i32) };
    }
    fn key(&self, vk: u16, ch: u16, up: bool) {
        let mut flags = KEYBD_EVENT_FLAGS(0);
        if ch != 0 {
            flags |= KEYEVENTF_UNICODE;
        }
        if up {
            flags |= KEYEVENTF_KEYUP;
        }
        let i = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: ch, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
        unsafe { SendInput(&[i], std::mem::size_of::<INPUT>() as i32) };
    }
    fn snap(&mut self, label: &str) {
        let procs = tree(self.root_pid);
        let mut wins: Vec<Value> = all_windows().into_iter().filter(|r| procs.contains_key(&pid_of(h(*r)))).map(|r| win_info(r, &procs)).collect();
        // What a GDI screen grab (the classic Print Screen path) sees inside
        // each visible window's rectangle right now.
        let shot = grab_screen2();
        for w in wins.iter_mut() {
            if w["visible"] == json!(true) {
                let r = &w["rect"];
                let st = shot.stats(r[0].as_i64().unwrap() as i32, r[1].as_i64().unwrap() as i32, r[2].as_i64().unwrap() as i32, r[3].as_i64().unwrap() as i32);
                w.as_object_mut().unwrap().insert("gdi_grab".into(), st);
            }
        }
        let fg = self.fg();
        self.log(json!({ "ev": "snap", "label": label, "foreground": fg, "processes": procs, "windows": wins }));
    }
    fn run(&mut self, steps: &[Value]) {
        for s in steps {
            let op = s["op"].as_str().unwrap_or("");
            let before = self.fg();
            let gi = |k: &str, d: i64| s[k].as_i64().unwrap_or(d) as i32;
            match op {
                "find" => {
                    let t = s["title"].as_str().unwrap();
                    let deadline = Instant::now() + Duration::from_secs(20);
                    let mut found = None;
                    while Instant::now() < deadline && found.is_none() {
                        found = find(t);
                        if found.is_none() {
                            std::thread::sleep(Duration::from_millis(200));
                        }
                    }
                    let r = found.unwrap_or_else(|| panic!("window not found: {t}"));
                    self.named.insert(s["as"].as_str().unwrap().into(), r);
                    if t != "BC-SPIKE call window" {
                        self.spike_hwnds.insert(r);
                        if self.root_pid == 0 {
                            self.root_pid = pid_of(h(r));
                        }
                    }
                    self.log(json!({ "ev": "find", "as": s["as"], "hwnd": r, "info": win_info(r, &tree(pid_of(h(r)))) }));
                    continue;
                }
                "click" => {
                    let (x, y) = self.point(s["target"].as_str().unwrap(), gi("dx", 0), gi("dy", 0));
                    let right = s["button"].as_str() == Some("right");
                    // Fast pass: start from a point outside (from_target), jump in,
                    // and press `lead_ms` after arriving (default 60 ms).
                    if let Some(ft) = s["from_target"].as_str() {
                        let (fx, fy) = self.point(ft, gi("from_dx", 0), gi("from_dy", 0));
                        self.mouse(fx, fy, MOUSE_EVENT_FLAGS(0));
                        std::thread::sleep(Duration::from_millis(150));
                    }
                    self.mouse(x, y, MOUSE_EVENT_FLAGS(0));
                    let lead = gi("lead_ms", 60) as u64;
                    if lead > 0 {
                        std::thread::sleep(Duration::from_millis(lead));
                    }
                    self.mouse(x, y, if right { MOUSEEVENTF_RIGHTDOWN } else { MOUSEEVENTF_LEFTDOWN });
                    std::thread::sleep(Duration::from_millis(40));
                    self.mouse(x, y, if right { MOUSEEVENTF_RIGHTUP } else { MOUSEEVENTF_LEFTUP });
                }
                "hover" => {
                    let (x, y) = self.point(s["target"].as_str().unwrap(), gi("dx", 0), gi("dy", 0));
                    self.mouse(x - 6, y, MOUSE_EVENT_FLAGS(0));
                    std::thread::sleep(Duration::from_millis(30));
                    self.mouse(x, y, MOUSE_EVENT_FLAGS(0));
                }
                "drag" => {
                    let (x, y) = self.point(s["target"].as_str().unwrap(), gi("dx", 0), gi("dy", 0));
                    let (bx, by, ms, n) = (gi("by_x", 200), gi("by_y", 0), gi("ms", 1000), gi("steps", 60).max(1));
                    self.mouse(x, y, MOUSE_EVENT_FLAGS(0));
                    std::thread::sleep(Duration::from_millis(60));
                    self.mouse(x, y, MOUSEEVENTF_LEFTDOWN);
                    std::thread::sleep(Duration::from_millis(gi("hold_ms", 80) as u64));
                    let t = Instant::now();
                    for i in 1..=n {
                        let f = i as f64 / n as f64;
                        // Out and back: the bar ends where it started.
                        let g = if f <= 0.5 { f * 2.0 } else { (1.0 - f) * 2.0 };
                        let (px, py) = (x + (bx as f64 * g) as i32, y + (by as f64 * g) as i32);
                        self.mouse(px.max(SCREEN2_X + 1), py, MOUSE_EVENT_FLAGS(0));
                        let due = Duration::from_secs_f64(ms as f64 / 1000.0 * f);
                        let el = t.elapsed();
                        if due > el {
                            std::thread::sleep(due - el);
                        }
                    }
                    self.mouse(x, y, MOUSEEVENTF_LEFTUP);
                }
                "type" => {
                    for ch in s["text"].as_str().unwrap_or("").encode_utf16() {
                        self.key(0, ch, false);
                        self.key(0, ch, true);
                        std::thread::sleep(Duration::from_millis(30));
                    }
                }
                "key" => {
                    let vk = gi("vk", 27) as u16;
                    self.key(vk, 0, false);
                    self.key(vk, 0, true);
                }
                "wait" => std::thread::sleep(Duration::from_millis(gi("ms", 500) as u64)),
                "snap" => {
                    let l = s["label"].as_str().unwrap_or("").to_string();
                    self.snap(&l);
                    continue;
                }
                "repeat" => {
                    let sub = s["steps"].as_array().cloned().unwrap_or_default();
                    for _ in 0..gi("times", 1) {
                        self.run(&sub);
                    }
                    continue;
                }
                _ => {}
            }
            std::thread::sleep(Duration::from_millis(s["settle_ms"].as_u64().unwrap_or(120)));
            let after = self.fg();
            let moved_to_spike = after["is_spike"] == json!(true);
            let lost_stage = before["is_stage"] == json!(true) && after["is_stage"] != json!(true);
            self.log(json!({ "ev": "step", "op": op, "step": s, "fg_before": before, "fg_after": after, "fg_moved_to_bar": moved_to_spike, "stage_lost_focus": lost_stage }));
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let script: Value = serde_json::from_str(&std::fs::read_to_string(&args[1]).expect("script")).expect("json");
    let out = args.iter().position(|a| a == "--out").and_then(|i| args.get(i + 1)).cloned().unwrap_or("driver.jsonl".into());
    let mut cursor = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut cursor);
    }
    // The window to hand back at the end: the user's, recorded by the caller
    // BEFORE it launched anything (--restore), else whatever is foreground now.
    let original_fg = args
        .iter()
        .position(|a| a == "--restore")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse::<isize>().ok())
        .map(h)
        .unwrap_or_else(|| unsafe { GetForegroundWindow() });
    let mut d = Driver {
        out: BufWriter::new(File::create(&out).expect("out")),
        named: HashMap::new(),
        t0: Instant::now(),
        spike_hwnds: HashSet::new(),
        vx: unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) },
        vy: unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) },
        vw: unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) },
        vh: unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) },
        root_pid: 0,
    };
    let start = json!({ "ev": "start", "original_foreground": d.fg(), "cursor": [cursor.x, cursor.y] });
    d.log(start);
    let steps = script["steps"].as_array().cloned().unwrap_or_default();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| d.run(&steps)));
    // Always hand the machine back: the cursor, then the user's window.
    unsafe {
        let _ = SetCursorPos(cursor.x, cursor.y);
        let _ = SetForegroundWindow(original_fg);
    }
    std::thread::sleep(Duration::from_millis(200));
    let end = json!({ "ev": "end", "ok": result.is_ok(), "restored_foreground": d.fg() });
    d.log(end);
}
