//! Document parsing (PLAN §5 `docs`, M2): PDF, DOCX and TXT to plain text.
//!
//! Limits (results/M2.md):
//! - files over [`MAX_BYTES`] (20 MB) are refused before reading;
//! - stored text is cut at [`MAX_CHARS`] characters (and says so);
//! - a DOCX's main XML part may expand to at most [`DOCX_XML_LIMIT`] (zip
//!   bombs);
//! - parsing must finish within [`TIME_LIMIT`]. The app enforces this by
//!   parsing in a child process it kills on time-out, which also contains a
//!   parser crash (the release build aborts on panic).
//!
//! Every failure is a [`DocError`] with one plain sentence; nothing leaves the
//! machine.

use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::Path;
use std::time::Duration;
use ts_rs::TS;

pub const MAX_BYTES: u64 = 20 * 1024 * 1024;
pub const MAX_CHARS: usize = 400_000;
pub const DOCX_XML_LIMIT: u64 = 64 * 1024 * 1024;
pub const TIME_LIMIT: Duration = Duration::from_secs(10);
/// A PDF with less extractable text than this is treated as scanned.
const MIN_PDF_TEXT: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub enum DocKind {
    Pdf,
    Docx,
    Txt,
}

impl DocKind {
    pub fn of(file_name: &str) -> Option<DocKind> {
        let ext = Path::new(file_name).extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "pdf" => Some(DocKind::Pdf),
            "docx" => Some(DocKind::Docx),
            "txt" | "md" => Some(DocKind::Txt),
            _ => None,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            DocKind::Pdf => "pdf",
            DocKind::Docx => "docx",
            DocKind::Txt => "txt",
        }
    }
    pub fn parse(s: &str) -> Option<DocKind> {
        match s {
            "pdf" => Some(DocKind::Pdf),
            "docx" => Some(DocKind::Docx),
            "txt" => Some(DocKind::Txt),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Parsed {
    pub kind: DocKind,
    pub text: String,
    pub bytes: u64,
    pub chars: u32,
    pub truncated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DocError {
    #[error("too big")]
    TooBig { bytes: u64 },
    #[error("unsupported type")]
    Unsupported,
    #[error("no text")]
    NoText,
    #[error("password-protected")]
    Protected,
    #[error("unreadable")]
    Unreadable,
    #[error("empty")]
    Empty,
    #[error("timed out")]
    TimedOut,
    #[error("can't open")]
    CantOpen,
}

impl DocError {
    /// One plain sentence for the user.
    pub fn message(&self, name: &str) -> String {
        match self {
            DocError::TooBig { bytes } => format!(
                "{name} is {:.0} MB; the limit is {} MB.",
                (*bytes as f64 / 1_048_576.0).ceil(),
                MAX_BYTES / 1_048_576
            ),
            DocError::Unsupported => format!("{name} isn't a PDF, DOCX or TXT file."),
            DocError::NoText => {
                format!("{name} has no text to read — it looks like a scanned image. Export it as a text PDF or DOCX.")
            }
            DocError::Protected => format!("{name} is password-protected. Save an unprotected copy and add that."),
            DocError::Unreadable => format!("{name} couldn't be read; the file may be damaged."),
            DocError::Empty => format!("{name} is empty."),
            DocError::TimedOut => format!(
                "{name} took longer than {} seconds to read, so it was skipped.",
                TIME_LIMIT.as_secs()
            ),
            DocError::CantOpen => {
                format!("{name} couldn't be opened. Check that it still exists and isn't open elsewhere.")
            }
        }
    }
}

/// Parse a file on disk (size checked before reading).
pub fn parse_file(path: &Path) -> Result<Parsed, DocError> {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let kind = DocKind::of(name).ok_or(DocError::Unsupported)?;
    let meta = std::fs::metadata(path).map_err(|_| DocError::CantOpen)?;
    if meta.len() > MAX_BYTES {
        return Err(DocError::TooBig { bytes: meta.len() });
    }
    let bytes = std::fs::read(path).map_err(|_| DocError::CantOpen)?;
    parse_bytes(kind, &bytes)
}

pub fn parse_bytes(kind: DocKind, bytes: &[u8]) -> Result<Parsed, DocError> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(DocError::TooBig {
            bytes: bytes.len() as u64,
        });
    }
    if bytes.is_empty() {
        return Err(DocError::Empty);
    }
    let raw = match kind {
        DocKind::Txt => txt(bytes),
        DocKind::Docx => docx(bytes)?,
        DocKind::Pdf => pdf(bytes)?,
    };
    let text = normalize(&raw);
    if kind == DocKind::Pdf && text.chars().filter(|c| c.is_alphanumeric()).count() < MIN_PDF_TEXT {
        return Err(DocError::NoText);
    }
    if text.is_empty() {
        return Err(DocError::Empty);
    }
    let (text, truncated) = cap(text);
    Ok(Parsed {
        kind,
        chars: text.chars().count() as u32,
        bytes: bytes.len() as u64,
        text,
        truncated,
    })
}

/// UTF-8 (BOM stripped), UTF-16 with a BOM, else Windows-1252-ish bytes.
fn txt(b: &[u8]) -> String {
    if let Some(rest) = b.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if b.len() >= 2 && (b[..2] == [0xFF, 0xFE] || b[..2] == [0xFE, 0xFF]) {
        let le = b[0] == 0xFF;
        let units: Vec<u16> = b[2..]
            .chunks_exact(2)
            .map(|c| {
                if le {
                    u16::from_le_bytes([c[0], c[1]])
                } else {
                    u16::from_be_bytes([c[0], c[1]])
                }
            })
            .collect();
        return String::from_utf16_lossy(&units);
    }
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => b.iter().map(|&c| c as char).collect(),
    }
}

/// The text of `word/document.xml`: runs (`w:t`), tabs, line breaks and
/// paragraph ends.
fn docx(b: &[u8]) -> Result<String, DocError> {
    use quick_xml::events::Event;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(b)).map_err(|_| DocError::Unreadable)?;
    // An encrypted DOCX is an OLE file, not a zip, so it already failed above;
    // a zip without this part isn't a Word document.
    let part = zip.by_name("word/document.xml").map_err(|_| DocError::Unreadable)?;
    let mut xml = Vec::new();
    part.take(DOCX_XML_LIMIT + 1)
        .read_to_end(&mut xml)
        .map_err(|_| DocError::Unreadable)?;
    if xml.len() as u64 > DOCX_XML_LIMIT {
        return Err(DocError::TooBig {
            bytes: xml.len() as u64,
        });
    }
    let mut r = quick_xml::Reader::from_reader(xml.as_slice());
    let mut out = String::new();
    let mut in_text = false;
    let mut buf = Vec::new();
    loop {
        match r.read_event_into(&mut buf) {
            Ok(Event::Start(e)) if e.local_name().as_ref() == b"t" => in_text = true,
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                b"t" => in_text = false,
                b"p" => out.push('\n'),
                _ => {}
            },
            Ok(Event::Empty(e)) => match e.local_name().as_ref() {
                b"tab" => out.push('\t'),
                b"br" | b"cr" | b"p" => out.push('\n'),
                _ => {}
            },
            Ok(Event::Text(t)) if in_text => {
                // Entities (&amp; …) are resolved here.
                out.push_str(&t.unescape().map_err(|_| DocError::Unreadable)?);
            }
            Ok(Event::Eof) => break,
            Err(_) => return Err(DocError::Unreadable),
            _ => {}
        }
        buf.clear();
    }
    Ok(out)
}

fn pdf(b: &[u8]) -> Result<String, DocError> {
    // A malformed PDF can make the parser panic. In tests and debug builds
    // this catches it; in the release build (panic = abort) the child process
    // dies and the app reports the file as unreadable.
    let owned = b.to_vec();
    match std::panic::catch_unwind(move || pdf_extract::extract_text_from_mem(&owned)) {
        Ok(Ok(t)) => Ok(t),
        Ok(Err(e)) => {
            let m = e.to_string().to_ascii_lowercase();
            if m.contains("encrypt") || m.contains("password") || m.contains("decrypt") {
                Err(DocError::Protected)
            } else {
                Err(DocError::Unreadable)
            }
        }
        Err(_) => Err(DocError::Unreadable),
    }
}

/// Line endings to `\n`, no NULs or trailing spaces, at most one blank line in
/// a row, trimmed.
fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut blank = 0;
    for line in s.replace("\r\n", "\n").replace('\r', "\n").split('\n') {
        let line = line.replace('\0', "");
        let line = line.trim_end();
        if line.trim().is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.trim().to_string()
}

fn cap(text: String) -> (String, bool) {
    match text.char_indices().nth(MAX_CHARS) {
        Some((i, _)) => (text[..i].to_string(), true),
        None => (text, false),
    }
}

/// Small documents made in code, so no third-party files are committed. Public
/// (not test-only) so the app's integration tests can use them too.
pub mod fixtures {
    /// A one-page PDF with `lines` drawn in Helvetica; no lines gives a page
    /// with only a filled rectangle (a "scanned" page with no text).
    pub fn pdf_with_text(lines: &[&str]) -> Vec<u8> {
        use lopdf::content::{Content, Operation};
        use lopdf::{dictionary, Document, Object, Stream};
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        });
        let resources_id = doc.add_object(dictionary! { "Font" => dictionary! { "F1" => font_id } });
        let mut ops = vec![];
        if lines.is_empty() {
            ops.push(Operation::new("re", vec![72.into(), 72.into(), 400.into(), 600.into()]));
            ops.push(Operation::new("f", vec![]));
        } else {
            ops.push(Operation::new("BT", vec![]));
            ops.push(Operation::new("Tf", vec!["F1".into(), 12.into()]));
            ops.push(Operation::new("Td", vec![72.into(), 720.into()]));
            ops.push(Operation::new("TL", vec![16.into()]));
            for l in lines {
                ops.push(Operation::new("Tj", vec![Object::string_literal(*l)]));
                ops.push(Operation::new("T*", vec![]));
            }
            ops.push(Operation::new("ET", vec![]));
        }
        let content = Content { operations: ops };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages_id, "Contents" => content_id,
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Kids" => vec![page_id.into()], "Count" => 1,
                "Resources" => resources_id, "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            }),
        );
        let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog_id);
        let mut out = Vec::new();
        doc.save_to(&mut out).unwrap();
        out
    }

    /// A minimal DOCX whose body is `paragraphs`, plus one paragraph with a
    /// tab and a line break.
    pub fn docx_with(paragraphs: &[&str]) -> Vec<u8> {
        use std::io::Write;
        let body: String = paragraphs
            .iter()
            .map(|p| {
                let esc = p.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
                format!("<w:p><w:r><w:t xml:space=\"preserve\">{esc}</w:t></w:r></w:p>")
            })
            .collect();
        let doc = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
             <w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
             <w:body>{body}<w:p><w:r><w:t>Tab</w:t><w:tab/><w:t>after</w:t><w:br/><w:t>next line</w:t></w:r></w:p>\
             </w:body></w:document>"
        );
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let o = zip::write::SimpleFileOptions::default();
            z.start_file("[Content_Types].xml", o).unwrap();
            z.write_all(
                b"<?xml version=\"1.0\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"/>",
            )
            .unwrap();
            z.start_file("word/document.xml", o).unwrap();
            z.write_all(doc.as_bytes()).unwrap();
            z.finish().unwrap();
        }
        buf.into_inner()
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::*;
    use super::*;

    #[test]
    fn kinds_from_names() {
        assert_eq!(DocKind::of("CV.PDF"), Some(DocKind::Pdf));
        assert_eq!(DocKind::of("a.b.docx"), Some(DocKind::Docx));
        assert_eq!(DocKind::of("notes.txt"), Some(DocKind::Txt));
        assert_eq!(DocKind::of("old.doc"), None);
        assert_eq!(DocKind::of("noext"), None);
    }

    #[test]
    fn text_files_in_common_encodings() {
        let p = parse_bytes(DocKind::Txt, "Résumé\r\n\r\n\r\n\r\nGo  \r\n".as_bytes()).unwrap();
        assert_eq!(p.text, "Résumé\n\nGo");
        let mut bom = vec![0xEF, 0xBB, 0xBF];
        bom.extend_from_slice("héllo".as_bytes());
        assert_eq!(parse_bytes(DocKind::Txt, &bom).unwrap().text, "héllo");
        let mut u16le = vec![0xFF, 0xFE];
        for u in "naïve".encode_utf16() {
            u16le.extend_from_slice(&u.to_le_bytes());
        }
        assert_eq!(parse_bytes(DocKind::Txt, &u16le).unwrap().text, "naïve");
        assert_eq!(
            parse_bytes(DocKind::Txt, &[0x63, 0x61, 0x66, 0xE9]).unwrap().text,
            "café"
        );
        assert_eq!(parse_bytes(DocKind::Txt, b""), Err(DocError::Empty));
        assert_eq!(parse_bytes(DocKind::Txt, b" \n\t\n"), Err(DocError::Empty));
    }

    #[test]
    fn docx_paragraphs_tabs_breaks_and_entities() {
        let b = docx_with(&["Alex Morgan", "Backend engineer — Go & Postgres <payments>"]);
        let p = parse_bytes(DocKind::Docx, &b).unwrap();
        assert_eq!(
            p.text,
            "Alex Morgan\nBackend engineer — Go & Postgres <payments>\nTab\tafter\nnext line"
        );
        assert_eq!(p.kind, DocKind::Docx);
        assert_eq!(p.bytes, b.len() as u64);
    }

    #[test]
    fn pdf_text_is_extracted() {
        let b = pdf_with_text(&["Alex Morgan", "Senior Backend Engineer at Acme"]);
        let p = parse_bytes(DocKind::Pdf, &b).unwrap();
        assert!(p.text.contains("Alex Morgan"), "{:?}", p.text);
        assert!(p.text.contains("Senior Backend Engineer at Acme"), "{:?}", p.text);
    }

    #[test]
    fn a_pdf_without_text_says_it_looks_scanned() {
        let b = pdf_with_text(&[]);
        assert_eq!(parse_bytes(DocKind::Pdf, &b), Err(DocError::NoText));
        assert!(DocError::NoText.message("scan.pdf").contains("scanned"));
    }

    #[test]
    fn damaged_files_fail_with_a_sentence_not_a_crash() {
        assert_eq!(
            parse_bytes(DocKind::Pdf, b"%PDF-1.7\n garbage"),
            Err(DocError::Unreadable)
        );
        assert_eq!(
            parse_bytes(DocKind::Docx, b"PK\x03\x04 not really"),
            Err(DocError::Unreadable)
        );
        assert_eq!(
            parse_bytes(DocKind::Docx, &pdf_with_text(&["x"])),
            Err(DocError::Unreadable)
        );
        for e in [
            DocError::Unreadable,
            DocError::Protected,
            DocError::TimedOut,
            DocError::CantOpen,
            DocError::Unsupported,
        ] {
            let m = e.message("cv.pdf");
            assert!(m.starts_with("cv.pdf") && m.ends_with('.'), "{m}");
        }
    }

    #[test]
    fn size_limits() {
        let dir = std::env::temp_dir().join(format!("bc-docs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let big = dir.join("big.txt");
        let f = std::fs::File::create(&big).unwrap();
        f.set_len(MAX_BYTES + 1).unwrap();
        drop(f);
        assert_eq!(parse_file(&big), Err(DocError::TooBig { bytes: MAX_BYTES + 1 }));
        assert_eq!(
            DocError::TooBig { bytes: 25 * 1_048_576 }.message("big.pdf"),
            "big.pdf is 25 MB; the limit is 20 MB."
        );
        assert_eq!(parse_file(&dir.join("missing.txt")), Err(DocError::CantOpen));
        assert_eq!(parse_file(&dir.join("x.doc")), Err(DocError::Unsupported));
        let _ = std::fs::remove_dir_all(&dir);

        let long = "word ".repeat(MAX_CHARS / 4);
        let p = parse_bytes(DocKind::Txt, long.as_bytes()).unwrap();
        assert!(p.truncated);
        assert_eq!(p.chars as usize, MAX_CHARS);
    }
}
