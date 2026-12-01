//! Documents (PLAN §5 `docs`, built in M2): PDF, DOCX and TXT to text, with
//! size and time limits, plus a local index. M1: plain text only, so the store
//! and the UI can be exercised; the parsers come in M2.

use crate::{CoreError, Result};

/// Text from a document, or why not.
pub fn to_text(file_name: &str, bytes: &[u8]) -> Result<String> {
    let lower = file_name.to_ascii_lowercase();
    if lower.ends_with(".txt") {
        return String::from_utf8(bytes.to_vec()).map_err(|_| CoreError::NotBuilt("non-UTF-8 text (M2)"));
    }
    Err(CoreError::NotBuilt("PDF and DOCX parsing (M2)"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_works_and_the_rest_says_not_built() {
        assert_eq!(to_text("cv.txt", b"hello").unwrap(), "hello");
        assert!(matches!(to_text("cv.pdf", b"%PDF"), Err(CoreError::NotBuilt(_))));
    }
}
