//! Reading an answer as it streams: the first line (the sentence to say), the
//! points, and the citation marks — with the marks taken out of the text the
//! bar shows. Also the format check the prompt's rules promise (PM review):
//! the first line is under 22 words, carries no citation and no markdown, and
//! every citation maps to a source that exists.

use serde::Serialize;
use ts_rs::TS;

/// What the bar draws. Marks are removed from the text; `marks` lists them in
/// order of first appearance ("1", "P", "J").
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub struct AnswerView {
    pub first_line: String,
    /// The first line is complete (a line break, a sentence end, or the end).
    pub first_complete: bool,
    pub points: Vec<String>,
    #[serde(skip)]
    pub marks: Vec<String>,
}

/// Parse `text` so far; `done` when the stream has ended.
pub fn parse(text: &str, done: bool) -> AnswerView {
    let mut marks = Vec::new();
    let text = text.replace("\r\n", "\n");
    let (first_raw, rest) = match text.split_once('\n') {
        Some((a, b)) => (a, Some(b)),
        None => (text.as_str(), None),
    };
    let first_line = clean_line(first_raw, &mut marks);
    // Complete at a line break, at the end, or at a sentence end that more
    // text has followed ("…Postgres. ").
    let first_complete = rest.is_some()
        || done
        || (first_raw.ends_with(' ')
            && first_raw.trim_end().ends_with(['.', '?', '!'])
            && first_raw.split_whitespace().count() >= 2);
    let mut points = Vec::new();
    if let Some(rest) = rest {
        let lines: Vec<&str> = rest.split('\n').collect();
        for (i, l) in lines.iter().enumerate() {
            // The last line may still be arriving; show it only when done.
            let mut line_marks = Vec::new();
            let c = clean_line(l, &mut line_marks);
            if i + 1 == lines.len() && !done && !rest.ends_with('\n') && c.split_whitespace().count() < 3 {
                continue;
            }
            for m in line_marks {
                if !marks.contains(&m) {
                    marks.push(m);
                }
            }
            if !c.is_empty() {
                points.push(c);
            }
        }
    }
    AnswerView {
        first_line,
        first_complete,
        points,
        marks,
    }
}

/// Strip list bullets, markdown emphasis and citation marks; collect marks.
fn clean_line(line: &str, marks: &mut Vec<String>) -> String {
    let mut l = line.trim();
    for b in ["- ", "* ", "• ", "– "] {
        if let Some(r) = l.strip_prefix(b) {
            l = r;
            break;
        }
    }
    // "1. " / "2) " numbering.
    if let Some(pos) = l.find(['.', ')']) {
        if pos > 0 && pos <= 2 && l[..pos].chars().all(|c| c.is_ascii_digit()) && l[pos + 1..].starts_with(' ') {
            l = l[pos + 1..].trim_start();
        }
    }
    let l = l.trim_start_matches('#').trim();
    let mut out = String::with_capacity(l.len());
    let chars: Vec<char> = l.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        // A mark follows a space or punctuation, never a word (arr[1]).
        if chars[i] == '[' && (i == 0 || !chars[i - 1].is_alphanumeric()) {
            if let Some(close) = chars[i + 1..].iter().position(|&c| c == ']') {
                let inner: String = chars[i + 1..i + 1 + close].iter().collect();
                let parts: Vec<&str> = inner.split(',').map(|p| p.trim()).collect();
                let all_marks = !parts.is_empty()
                    && parts
                        .iter()
                        .all(|p| !p.is_empty() && (p.chars().all(|c| c.is_ascii_digit()) || *p == "P" || *p == "J"));
                if all_marks {
                    for p in parts {
                        if !marks.iter().any(|m| m == p) {
                            marks.push(p.to_string());
                        }
                    }
                    // Drop the space before a mark too.
                    while out.ends_with(' ') {
                        out.pop();
                    }
                    i += close + 2;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out.replace("**", "").replace("__", "").trim().to_string()
}

/// The prompt's format rules, checked on a finished answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormatCheck {
    pub first_line_words: usize,
    pub first_line_has_citation: bool,
    pub first_line_has_markdown: bool,
    /// Marks that don't map to a source given to the model.
    pub unknown_marks: Vec<String>,
}

impl FormatCheck {
    pub fn ok(&self) -> bool {
        self.first_line_words > 0
            && self.first_line_words < 22
            && !self.first_line_has_citation
            && !self.first_line_has_markdown
            && self.unknown_marks.is_empty()
    }
}

/// Check `text` against the rules, given how many numbered sources were sent
/// and whether the prefix held [P] and [J] backgrounds.
pub fn check(text: &str, sources: usize, has_profile: bool, has_role: bool) -> FormatCheck {
    let first_raw = text.split('\n').next().unwrap_or("");
    let mut first_marks = Vec::new();
    let _ = clean_line(first_raw, &mut first_marks);
    let v = parse(text, true);
    let unknown_marks = v
        .marks
        .iter()
        .filter(|m| match m.as_str() {
            "P" => !has_profile,
            "J" => !has_role,
            n => n.parse::<usize>().map(|i| i == 0 || i > sources).unwrap_or(true),
        })
        .cloned()
        .collect();
    let raw = first_raw.trim();
    FormatCheck {
        first_line_words: v.first_line.split_whitespace().count(),
        first_line_has_citation: !first_marks.is_empty(),
        first_line_has_markdown: raw.starts_with(['#', '-', '*', '•', '>'])
            || raw.contains("**")
            || raw.contains("__")
            || raw.contains('`'),
        unknown_marks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = "I led a zero-downtime move of our ledger from MySQL to Postgres.\n- We dual-wrote for two weeks, then cut over behind one flag [1].\n- Rollback stayed a single switch the whole time [1, 2].\n- The role's 40k requests per second is the same scale [J].\n- I'd start by mapping the settlement paths [P].";

    #[test]
    fn parses_first_line_points_and_marks() {
        let v = parse(ANSWER, true);
        assert_eq!(
            v.first_line,
            "I led a zero-downtime move of our ledger from MySQL to Postgres."
        );
        assert!(v.first_complete);
        assert_eq!(v.points.len(), 4);
        assert_eq!(
            v.points[0],
            "We dual-wrote for two weeks, then cut over behind one flag."
        );
        assert_eq!(v.points[1], "Rollback stayed a single switch the whole time.");
        assert_eq!(v.marks, vec!["1", "2", "J", "P"]);
        // Markdown and numbering are cleaned for display.
        let v = parse("**Yes, I have.**\n1. First thing\n2) Second thing", true);
        assert_eq!(v.first_line, "Yes, I have.");
        assert_eq!(v.points, vec!["First thing", "Second thing"]);
    }

    #[test]
    fn while_streaming_the_first_line_completes_at_its_end() {
        let v = parse("I led the ledger move", false);
        assert!(!v.first_complete);
        assert!(v.points.is_empty());
        let v = parse("I led the ledger move. ", false);
        assert!(v.first_complete, "a sentence end with more coming");
        let v = parse("I led the ledger move.\n- We dual", false);
        assert!(v.first_complete);
        assert!(v.points.is_empty(), "a half-arrived short point waits");
        assert!(parse("Yes.", true).first_complete);
    }

    #[test]
    fn the_format_check_holds_on_a_good_answer() {
        let c = check(ANSWER, 2, true, true);
        assert!(c.ok(), "{c:?}");
        assert_eq!(c.first_line_words, 12);
    }

    #[test]
    fn the_format_check_catches_each_rule() {
        let long = format!("{}.\n- point", "word ".repeat(22).trim());
        assert!(!check(&long, 1, false, false).ok());
        let cited = check("I led the ledger move [1].\n- point", 1, false, false);
        assert!(cited.first_line_has_citation && !cited.ok());
        let md = check("**I led the ledger move.**\n- point", 1, false, false);
        assert!(md.first_line_has_markdown && !md.ok());
        let bad = check("I led it.\n- one [3]\n- two [J]\n- three [0]", 2, true, false);
        assert_eq!(bad.unknown_marks, vec!["3", "J", "0"]);
        // [1] is a citation; [x] or [link] is text.
        let v = parse("Use arr[1] carefully [1].\n- see [docs]", true);
        assert_eq!(v.marks, vec!["1"]);
        assert!(v.points[0].contains("[docs]"));
    }
}
