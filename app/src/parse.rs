//! Document parsing off the UI thread, in a child process.
//!
//! `braincue --parse-doc IN` parses one file. It writes its result to stdout,
//! after a marker line, and never to disk, so résumé text never sits in
//! `%TEMP%` (M2 review).
//!
//! Before reading the file, the child puts itself in a Windows job object
//! with a memory cap ([`MEMORY_CAP`]). A hostile PDF that balloons hits the
//! cap: the allocation fails, the child dies, and the app reports the file
//! as unreadable.
//!
//! The app runs the child with a time limit and kills it on time-out, so a
//! slow file can't hang the app. A parser crash (the release build aborts on
//! panic) can't take the app down either.

use bc_core::docs::{self, DocError, Parsed};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const ARG: &str = "--parse-doc";
/// The parse child's memory cap (job object, committed memory).
pub const MEMORY_CAP: usize = 512 * 1024 * 1024;
/// Everything before this line on stdout is ignored (a library may print).
const MARKER: &str = "\u{1e}BRAINCUE-PARSE-RESULT\u{1e}";

/// What the child reports.
#[derive(Serialize, Deserialize)]
pub struct ChildReport {
    pub result: Result<Parsed, DocError>,
    /// The memory cap the child runs under, in MB (0 when it couldn't be set).
    pub memory_cap_mb: u32,
}

/// Cap this process's memory with a job object (Windows).
#[cfg(windows)]
fn cap_memory(bytes: usize) -> bool {
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
    };
    use windows::Win32::System::Threading::GetCurrentProcess;
    unsafe {
        let Ok(job) = CreateJobObjectW(None, None) else {
            return false;
        };
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY;
        info.ProcessMemoryLimit = bytes;
        let set = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        // The job handle stays open for the child's life (it exits soon).
        set.is_ok() && AssignProcessToJobObject(job, GetCurrentProcess()).is_ok()
    }
}

#[cfg(not(windows))]
fn cap_memory(_: usize) -> bool {
    false
}

/// The child's side: cap memory, parse IN, write the report after the marker.
pub fn child_main(input: &str) -> i32 {
    let capped = cap_memory(MEMORY_CAP);
    let report = ChildReport {
        result: docs::parse_file(Path::new(input)),
        memory_cap_mb: if capped { (MEMORY_CAP / (1024 * 1024)) as u32 } else { 0 },
    };
    let Ok(json) = serde_json::to_string(&report) else {
        return 2;
    };
    let mut out = std::io::stdout().lock();
    if writeln!(out, "\n{MARKER}\n{json}").is_err() || out.flush().is_err() {
        return 2;
    }
    0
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
    parse_report(exe, path, limit).map(|r| r.result).unwrap_or_else(Err)
}

/// The child's whole report (tests check the memory cap).
pub fn parse_report(exe: &Path, path: &Path, limit: Duration) -> Result<ChildReport, DocError> {
    // Cheap checks first, without a process.
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    docs::DocKind::of(name).ok_or(DocError::Unsupported)?;
    let meta = std::fs::metadata(path).map_err(|_| DocError::CantOpen)?;
    if meta.len() > docs::MAX_BYTES {
        return Err(DocError::TooBig { bytes: meta.len() });
    }
    let mut cmd = Command::new(exe);
    cmd.arg(ARG)
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().map_err(|_| DocError::Unreadable)?;
    // Read stdout on its own thread: a large result fills the pipe, and the
    // child would block writing while we only wait.
    let mut stdout = child.stdout.take().ok_or(DocError::Unreadable)?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        buf
    });
    let deadline = Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            _ => break None,
        }
    };
    match status {
        None => {
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
            Err(DocError::TimedOut)
        }
        Some(s) if s.success() => {
            let buf = reader.join().unwrap_or_default();
            let text = String::from_utf8_lossy(&buf);
            text.rsplit_once(MARKER)
                .and_then(|(_, json)| serde_json::from_str::<ChildReport>(json.trim()).ok())
                .ok_or(DocError::Unreadable)
        }
        // The parser crashed, or hit the memory cap, on this file.
        Some(_) => {
            let _ = reader.join();
            Err(DocError::Unreadable)
        }
    }
}
