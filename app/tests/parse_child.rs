//! Document parsing in a child process (the real app binary in
//! `--parse-doc` mode): results come back, failures are one sentence, and a
//! file that takes too long is cut off by the time limit.

use bc_core::docs::fixtures::{docx_with, pdf_with_text};
use bc_core::docs::DocError;
use braincue_lib::parse::parse_with;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn exe() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_braincue"))
}

/// One folder per test (tests run in parallel and each removes its own).
fn dir(test: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("braincue-parse-test-{}-{test}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn pdf_docx_and_txt_parse_in_the_child() {
    let d = dir("ok");
    let pdf = d.join("Alex Morgan cv.pdf");
    std::fs::write(
        &pdf,
        pdf_with_text(&["Alex Morgan", "Backend engineer, Go and Postgres"]),
    )
    .unwrap();
    let docx = d.join("notes.docx");
    std::fs::write(&docx, docx_with(&["Payments migration", "Ledger on-call"])).unwrap();
    let txt = d.join("jd.txt");
    std::fs::write(&txt, "We're hiring a Backend Engineer.").unwrap();

    let limit = Duration::from_secs(10);
    let p = parse_with(exe(), &pdf, limit).unwrap();
    assert!(p.text.contains("Backend engineer, Go and Postgres"), "{}", p.text);
    let x = parse_with(exe(), &docx, limit).unwrap();
    assert!(x.text.starts_with("Payments migration\nLedger on-call"), "{}", x.text);
    assert_eq!(
        parse_with(exe(), &txt, limit).unwrap().text,
        "We're hiring a Backend Engineer."
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn failures_come_back_as_errors_not_crashes() {
    let d = dir("fail");
    let scan = d.join("scan.pdf");
    std::fs::write(&scan, pdf_with_text(&[])).unwrap();
    let broken = d.join("broken.pdf");
    std::fs::write(&broken, b"%PDF-1.4\n%%EOF garbage \x00\x01\x02").unwrap();
    let big = d.join("big.txt");
    std::fs::File::create(&big)
        .unwrap()
        .set_len(bc_core::docs::MAX_BYTES + 1)
        .unwrap();

    let limit = Duration::from_secs(10);
    assert_eq!(parse_with(exe(), &scan, limit), Err(DocError::NoText));
    assert_eq!(parse_with(exe(), &broken, limit), Err(DocError::Unreadable));
    assert!(matches!(parse_with(exe(), &big, limit), Err(DocError::TooBig { .. })));
    assert_eq!(parse_with(exe(), &d.join("gone.pdf"), limit), Err(DocError::CantOpen));
    assert_eq!(parse_with(exe(), &d.join("old.doc"), limit), Err(DocError::Unsupported));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_time_limit_kills_a_slow_parse() {
    let d = dir("slow");
    let pdf = d.join("slow.pdf");
    std::fs::write(&pdf, pdf_with_text(&["text"])).unwrap();
    // No real parse finishes in 1 ms (the child alone takes longer to start),
    // so this exercises the kill path.
    let t = Instant::now();
    assert_eq!(
        parse_with(exe(), &pdf, Duration::from_millis(1)),
        Err(DocError::TimedOut)
    );
    assert!(t.elapsed() < Duration::from_secs(5));
    let _ = std::fs::remove_dir_all(&d);
}
