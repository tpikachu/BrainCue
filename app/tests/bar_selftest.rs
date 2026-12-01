//! The live bar's stealth, checked on the real app binary (Windows):
//! - the capture flag is set BEFORE the first show, the bar is a no-activate
//!   tool window, and showing it doesn't change the foreground window (M0/M1);
//! - the heal loop runs only while the bar is visible, and a show after a
//!   period with the loop stopped still restores the flag first (decision 17);
//! - typing mode hands the focus back to our own main window (decision 17).
//!
//! The app runs in a `--self-test-*` mode: the windows on the second monitor
//! when there is one, its data in a throwaway folder.

#![cfg(windows)]

use std::process::Command;
use std::time::{Duration, Instant};

fn run_selftest(mode: &str) -> serde_json::Value {
    let dir = std::env::temp_dir().join(format!("braincue-selftest-{mode}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("out.json");
    let mut child = Command::new(env!("CARGO_BIN_EXE_braincue"))
        .args([&format!("--self-test-{mode}"), out.to_str().unwrap()])
        .env("BRAINCUE_DATA_DIR", dir.join("data"))
        .env("BRAINCUE_TEST_SCREEN2", "1")
        .spawn()
        .expect("start braincue");
    let deadline = Instant::now() + Duration::from_secs(90);
    while !out.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(200));
    }
    let _ = child.wait_timeout_or_kill(Duration::from_secs(10));
    let text = std::fs::read_to_string(&out).expect("the self-test wrote its report");
    let _ = std::fs::remove_dir_all(&dir);
    serde_json::from_str(&text).unwrap()
}

#[test]
fn bar_is_excluded_before_every_show_heals_only_while_visible_and_never_takes_the_focus() {
    let r = run_selftest("bar");
    // First show.
    assert_eq!(r["visible_before_show"], false, "{r}");
    assert_eq!(
        r["affinity_at_creation"], 0x11,
        "excluded at creation, while hidden: {r}"
    );
    assert_eq!(r["loop_before_first_show"], false, "no loop while hidden: {r}");
    assert_eq!(
        r["loop_running_at_first_show"], true,
        "loop starts before the show: {r}"
    );
    assert_eq!(
        r["affinity_before_show"], 0x11,
        "flag must be set before the first show: {r}"
    );
    assert_eq!(r["affinity_after_show"], 0x11, "{r}");
    assert_eq!(r["visible_after_show"], true, "{r}");
    assert_eq!(r["loop_while_shown"], true, "{r}");
    assert_eq!(
        r["foreground_before"], r["foreground_after"],
        "showing the bar moved the focus: {r}"
    );
    assert_ne!(r["foreground_after"], r["bar_hwnd"], "{r}");
    let styles: Vec<&str> = r["styles"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s.as_str())
        .collect();
    assert!(styles.contains(&"TOOLWINDOW") && styles.contains(&"NOACTIVATE"), "{r}");
    assert!(!styles.contains(&"APPWINDOW"), "{r}");
    // Hidden: the loop stopped, so a stripped flag stays stripped...
    assert_eq!(r["loop_after_hide"], false, "loop must stop after hide: {r}");
    assert_eq!(r["affinity_while_hidden_stopped"], 0, "{r}");
    // ...until the next show restores it BEFORE showing.
    assert_eq!(r["second_was_visible"], false, "{r}");
    assert_eq!(r["loop_running_at_second_show"], true, "{r}");
    assert_eq!(
        r["affinity_before_second_show"], 0x11,
        "flag must be back before the second show: {r}"
    );
    assert_eq!(r["visible_after_second_show"], true, "{r}");
    assert_eq!(r["affinity_after_second_show"], 0x11, "{r}");
}

#[test]
fn typing_hands_the_focus_back_to_our_own_main_window() {
    let r = run_selftest("typing");
    if let Some(why) = r.get("skipped") {
        eprintln!("skipped: {why}");
        return;
    }
    assert_eq!(
        r["fg_main_after_click"], true,
        "setup: the main window has the focus: {r}"
    );
    assert_eq!(r["fg_bar_while_typing"], true, "typing takes the focus on purpose: {r}");
    assert_eq!(r["fg_main_after_end"], true, "focus back to the main window: {r}");
    assert_eq!(r["end_focus_ok"], true, "{r}");
    assert_eq!(r["noactivate_back"], true, "{r}");
}

trait WaitOrKill {
    fn wait_timeout_or_kill(&mut self, t: Duration) -> std::io::Result<()>;
}

impl WaitOrKill for std::process::Child {
    fn wait_timeout_or_kill(&mut self, t: Duration) -> std::io::Result<()> {
        let deadline = Instant::now() + t;
        while Instant::now() < deadline {
            if self.try_wait()?.is_some() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        self.kill()
    }
}
