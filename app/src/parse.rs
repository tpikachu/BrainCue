//! Document parsing off the UI thread, in a child process.
//!
//! `braincue --parse-doc IN OUT` parses one file and writes the result as JSON
//! to OUT. The app runs it with a time limit and kills it on time-out, so a
//! slow or hostile file can't hang the app, and a parser crash (the release
//! build aborts on panic) can't take the app down.

use bc_core::docs::{self, DocError, Parsed};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const ARG: &str = "--parse-doc";

/// The child's side: parse IN, write `Result<Parsed, DocError>` to OUT.
pub fn child_main(input: &str, output: &str) -> i32 {
    let res: Result<Parsed, DocError> = docs::parse_file(Path::new(input));
    match serde_json::to_vec(&res) {
        Ok(b) if std::fs::write(output, &b).is_ok() => 0,
        _ => 2,
    }
}

/// The parent's side: parse `path` in a child (this executable), within
/// `limit`.
pub fn parse_isolated(path: &Path, limit: Duration) -> Result<Parsed, DocError> {
    let exe = std::env::current_exe().map_err(|_| DocError::Unreadable)?;
    parse_with(&exe, path, limit)
}

/// [`parse_isolated`] with the child executable given (tests run the real app
/// binary).
pub fn parse_with(exe: &Path, path: &Path, limit: Duration) -> Result<Parsed, DocError> {
    // Cheap checks first, without a process.
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    docs::DocKind::of(name).ok_or(DocError::Unsupported)?;
    let meta = std::fs::metadata(path).map_err(|_| DocError::CantOpen)?;
    if meta.len() > docs::MAX_BYTES {
        return Err(DocError::TooBig { bytes: meta.len() });
    }
    let out = temp_out();
    let mut cmd = Command::new(exe);
    cmd.arg(ARG)
        .arg(path)
        .arg(&out)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().map_err(|_| DocError::Unreadable)?;
    let deadline = Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            _ => break None,
        }
    };
    let result = match status {
        None => {
            let _ = child.kill();
            let _ = child.wait();
            Err(DocError::TimedOut)
        }
        Some(s) if s.success() => std::fs::read(&out)
            .ok()
            .and_then(|b| serde_json::from_slice::<Result<Parsed, DocError>>(&b).ok())
            .unwrap_or(Err(DocError::Unreadable)),
        // The parser crashed on this file.
        Some(_) => Err(DocError::Unreadable),
    };
    let _ = std::fs::remove_file(&out);
    result
}

fn temp_out() -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    std::env::temp_dir().join(format!(
        "braincue-parse-{}-{}.json",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ))
}
