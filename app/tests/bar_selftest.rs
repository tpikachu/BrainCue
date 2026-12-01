//! The live bar's M0 behaviour, checked on the real app binary (Windows):
//! the capture flag is set BEFORE the first show, the bar is a no-activate tool
//! window, and showing it doesn't change the foreground window.
//!
//! The app runs in `--self-test-bar` mode: no main window, the bar on the
//! second monitor when there is one, its data in a throwaway folder.

#![cfg(windows)]

use std::process::Command;
use std::time::{Duration, Instant};

#[test]
fn bar_is_excluded_before_its_first_show_and_never_takes_the_focus() {
    let dir = std::env::temp_dir().join(format!("braincue-selftest-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("bar.json");
    let mut child = Command::new(env!("CARGO_BIN_EXE_braincue"))
        .args(["--self-test-bar", out.to_str().unwrap()])
        .env("BRAINCUE_DATA_DIR", dir.join("data"))
        .env("BRAINCUE_TEST_SCREEN2", "1")
        .spawn()
        .expect("start braincue");
    let deadline = Instant::now() + Duration::from_secs(60);
    while !out.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(200));
    }
    let _ = child.wait_timeout_or_kill(Duration::from_secs(10));
    let text = std::fs::read_to_string(&out).expect("the self-test wrote its report");
    let r: serde_json::Value = serde_json::from_str(&text).unwrap();
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(r["visible_before_show"], false, "{r}");
    assert_eq!(
        r["affinity_before_show"], 0x11,
        "flag must be set before the first show: {r}"
    );
    assert_eq!(r["affinity_after_show"], 0x11, "{r}");
    assert_eq!(r["visible_after_show"], true, "{r}");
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
