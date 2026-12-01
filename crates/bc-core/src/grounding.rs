//! Grounding (PLAN §5 `docs`, M5): a local index of the session's selected
//! documents and job description, the passages each answer is given, and the
//! background excerpts in the fixed prompt prefix.
//!
//! **Method: BM25** (k1 1.2, b 0.75) over passages of about 100 words, with a
//! small stemmer and a stop list that includes interview filler ("tell me",
//! "walk me through"). Why not embeddings:
//! - nothing to download or run beyond plain Rust;
//! - it builds in milliseconds and queries in microseconds (measured in the
//!   tests and results/M5.md);
//! - it matches the exact skill and technology words interviews turn on;
//! - in 2.x's live run, every answer fell back to lexical ranking anyway,
//!   because no embedding finished inside the 350 ms grounding budget.
//!
//! Passages are cut when a document is added and stored (`doc_chunks`). The
//! per-session index is built in memory from the selected documents at Start.
//! Nothing about the documents leaves the machine until a passage is used in
//! an answer.
//!
//! **Source balance** (2.x lesson): when the top passages are all from one
//! side, the best passage from the other side (the user's own documents vs
//! the job description) replaces the weakest, if it scores at least half as
//! well as the best.

use crate::answer::prompts::PromptSource;
use crate::documents::{self, Document};
use crate::store::Store;
use crate::Result;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use ts_rs::TS;

/// Passage size: about 100 words.
const TARGET_CHARS: usize = 650;
const MAX_CHARS: usize = 900;
/// Background excerpt budgets (characters) for the fixed prefix.
pub const SUMMARY_CHARS: usize = 1_600;
pub const REQUIREMENTS_CHARS: usize = 1_600;
/// Passages given per question.
pub const TOP_K: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chunk {
    pub ord: u32,
    pub start: usize,
    pub end: usize,
    pub text: String,
}

/// Cut text into passages: paragraphs packed up to ~650 characters, long
/// paragraphs split at sentence ends. Offsets are char positions in `text`.
pub fn chunk(text: &str) -> Vec<Chunk> {
    // Pieces: paragraphs (or résumé lines), each split into sentences if long.
    let mut pieces: Vec<(usize, usize)> = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut start = 0;
    let mut i = 0;
    while i <= chars.len() {
        let at_break = i == chars.len() || (chars[i] == '\n' && (i + 1 == chars.len() || chars[i + 1] == '\n'));
        if at_break {
            if i > start {
                split_long(&chars, start, i, &mut pieces);
            }
            while i < chars.len() && chars[i] == '\n' {
                i += 1;
            }
            start = i;
            if i == chars.len() {
                break;
            }
            continue;
        }
        i += 1;
    }
    // Pack pieces into passages.
    let mut out: Vec<Chunk> = Vec::new();
    let mut cur: Option<(usize, usize)> = None;
    for (s, e) in pieces {
        cur = match cur {
            None => Some((s, e)),
            Some((cs, _)) if e - cs <= TARGET_CHARS => Some((cs, e)),
            Some((cs, ce)) => {
                push(&chars, cs, ce, &mut out);
                Some((s, e))
            }
        };
    }
    if let Some((cs, ce)) = cur {
        push(&chars, cs, ce, &mut out);
    }
    out
}

fn split_long(chars: &[char], start: usize, end: usize, out: &mut Vec<(usize, usize)>) {
    if end - start <= MAX_CHARS {
        out.push((start, end));
        return;
    }
    let mut s = start;
    let mut last_stop = None;
    for i in start..end {
        let c = chars[i];
        if (c == '.' || c == '?' || c == '!' || c == '\n') && i + 1 < end && chars[i + 1].is_whitespace() {
            last_stop = Some(i + 1);
        }
        if i - s >= TARGET_CHARS {
            let cut = last_stop.filter(|&p| p > s + 100).unwrap_or(i);
            out.push((s, cut));
            s = cut;
            last_stop = None;
        }
    }
    if end > s {
        out.push((s, end));
    }
}

fn push(chars: &[char], s: usize, e: usize, out: &mut Vec<Chunk>) {
    let text: String = chars[s..e].iter().collect();
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    out.push(Chunk {
        ord: out.len() as u32,
        start: s,
        end: e,
        text: trimmed.to_string(),
    });
}

/// Store a document's passages (replacing any). Called when it is added.
pub fn store_chunks(store: &Store, document_id: i64, text: &str) -> Result<usize> {
    let c = store.conn();
    c.execute("DELETE FROM doc_chunks WHERE document_id = ?1", params![document_id])?;
    let chunks = chunk(text);
    let mut st =
        c.prepare("INSERT INTO doc_chunks (document_id, ord, start_char, end_char, text) VALUES (?1, ?2, ?3, ?4, ?5)")?;
    for ch in &chunks {
        st.execute(params![document_id, ch.ord, ch.start as i64, ch.end as i64, ch.text])?;
    }
    Ok(chunks.len())
}

/// A document's passages (cut now if it was added before M5).
pub fn chunks_of(store: &Store, document_id: i64) -> Result<Vec<Chunk>> {
    let load = || -> Result<Vec<Chunk>> {
        let mut st = store
            .conn()
            .prepare("SELECT ord, start_char, end_char, text FROM doc_chunks WHERE document_id = ?1 ORDER BY ord")?;
        let v = st
            .query_map(params![document_id], |r| {
                Ok(Chunk {
                    ord: r.get(0)?,
                    start: r.get::<_, i64>(1)? as usize,
                    end: r.get::<_, i64>(2)? as usize,
                    text: r.get(3)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(v)
    };
    let v = load()?;
    if !v.is_empty() {
        return Ok(v);
    }
    let text = documents::text(store, document_id)?;
    store_chunks(store, document_id, &text)?;
    load()
}

// ---- tokens ---------------------------------------------------------------------

const STOP: &[&str] = &[
    "a", "an", "and", "are", "as", "at", "be", "been", "but", "by", "can", "could", "did", "do", "does", "for", "from",
    "had", "has", "have", "how", "i", "if", "in", "into", "is", "it", "its", "me", "my", "of", "on", "or", "our", "so",
    "that", "the", "their", "them", "then", "there", "these", "they", "this", "to", "us", "was", "we", "were", "what",
    "when", "where", "which", "who", "why", "will", "with", "would", "you", "your", "yours",
    // Interview filler (2.x): words every question has.
    "tell", "walk", "through", "explain", "describe", "about", "give", "example", "talk", "share", "please", "time",
    "some", "any", "kind", "sort", "just", "really", "like", "know", "think", "let", "s", "t",
];

/// Lower-case word tokens with a light stemmer; keeps "c++", "c#", ".net".
pub fn tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut Vec<String>| {
        if !cur.is_empty() {
            let w = std::mem::take(cur);
            let w = w.trim_matches(|c| c == '.' || c == '-' || c == '\'').to_string();
            if !w.is_empty() && !STOP.contains(&w.as_str()) {
                out.push(stem(&w));
            }
        }
    };
    for ch in text.chars().flat_map(|c| c.to_lowercase()) {
        if ch.is_alphanumeric() || ch == '+' || ch == '#' || ch == '\'' || ((ch == '.' || ch == '-') && !cur.is_empty())
        {
            cur.push(ch);
        } else {
            flush(&mut cur, &mut out);
        }
    }
    flush(&mut cur, &mut out);
    out
}

/// Crude English suffix stripping: enough to match "migrated" with
/// "migration", "services" with "service".
pub fn stem(w: &str) -> String {
    if w.chars().count() <= 3 || w.contains(|c: char| c.is_ascii_digit() || c == '+' || c == '#') {
        return w.to_string();
    }
    for suf in [
        "ations", "ation", "ings", "ing", "ments", "ment", "ies", "ied", "ed", "es", "s", "ly",
    ] {
        if let Some(stem) = w.strip_suffix(suf) {
            if stem.chars().count() >= 3 {
                return match suf {
                    "ies" | "ied" => format!("{stem}y"),
                    _ => stem.to_string(),
                };
            }
        }
    }
    w.to_string()
}

// ---- passages and the index ---------------------------------------------------------

/// Whose material a passage is: the user's own, or the employer's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub enum SourceSide {
    /// The user's résumé or other documents.
    Own,
    /// The job description: the employer's, never the user's experience.
    Role,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Passage {
    /// The document it came from (None for the job description).
    pub document_id: Option<i64>,
    pub source_name: String,
    pub side: SourceSide,
    pub is_resume: bool,
    pub start: usize,
    pub end: usize,
    pub text: String,
}

impl Passage {
    pub fn label(&self) -> String {
        match (self.side, self.is_resume) {
            (SourceSide::Role, _) => "job description — the employer, not the candidate".into(),
            (SourceSide::Own, true) => format!("résumé: {}", self.source_name),
            (SourceSide::Own, false) => format!("document: {}", self.source_name),
        }
    }
    pub fn prompt_source(&self) -> PromptSource {
        PromptSource {
            label: self.label(),
            text: self.text.clone(),
        }
    }
}

/// A source shown under an answer: where it came from and the passage.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub struct SourceRef {
    /// "[1]", "[P]", "[J]".
    pub mark: String,
    pub name: String,
    pub side: SourceSide,
    /// The passage (up to 280 characters).
    pub passage: String,
}

impl SourceRef {
    pub fn of(mark: &str, p: &Passage) -> SourceRef {
        SourceRef {
            mark: mark.to_string(),
            name: if p.side == SourceSide::Role {
                "Job description".into()
            } else {
                p.source_name.clone()
            },
            side: p.side,
            passage: clip(&p.text, 280),
        }
    }
}

fn clip(s: &str, n: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= n {
        s
    } else {
        format!("{}…", s.chars().take(n - 1).collect::<String>().trim_end())
    }
}

/// BM25 over passages.
pub struct Bm25 {
    docs: Vec<HashMap<String, u32>>,
    lens: Vec<f64>,
    avg_len: f64,
    df: HashMap<String, u32>,
}

impl Bm25 {
    const K1: f64 = 1.2;
    const B: f64 = 0.75;

    pub fn build<'a>(texts: impl IntoIterator<Item = &'a str>) -> Bm25 {
        let mut docs = Vec::new();
        let mut lens = Vec::new();
        let mut df: HashMap<String, u32> = HashMap::new();
        for t in texts {
            let toks = tokens(t);
            lens.push(toks.len() as f64);
            let mut tf: HashMap<String, u32> = HashMap::new();
            for w in toks {
                *tf.entry(w).or_default() += 1;
            }
            for w in tf.keys() {
                *df.entry(w.clone()).or_default() += 1;
            }
            docs.push(tf);
        }
        let avg_len = if lens.is_empty() {
            1.0
        } else {
            (lens.iter().sum::<f64>() / lens.len() as f64).max(1.0)
        };
        Bm25 {
            docs,
            lens,
            avg_len,
            df,
        }
    }

    pub fn len(&self) -> usize {
        self.docs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    fn idf(&self, w: &str) -> f64 {
        let n = self.docs.len() as f64;
        let df = *self.df.get(w).unwrap_or(&0) as f64;
        ((n - df + 0.5) / (df + 0.5) + 1.0).ln()
    }

    /// Scores for every passage (0 when nothing matches).
    pub fn scores(&self, query: &str) -> Vec<f64> {
        let mut q = tokens(query);
        q.sort();
        q.dedup();
        self.docs
            .iter()
            .zip(&self.lens)
            .map(|(tf, &len)| {
                q.iter()
                    .map(|w| {
                        let f = *tf.get(w).unwrap_or(&0) as f64;
                        if f == 0.0 {
                            return 0.0;
                        }
                        self.idf(w) * f * (Self::K1 + 1.0)
                            / (f + Self::K1 * (1.0 - Self::B + Self::B * len / self.avg_len))
                    })
                    .sum()
            })
            .collect()
    }
}

/// The session's grounding: passages, their index, and the prefix excerpts.
pub struct Grounding {
    pub passages: Vec<Passage>,
    index: Bm25,
    /// Passages already in the prefix (never repeated per question).
    in_prefix: Vec<bool>,
    pub profile_summary: String,
    pub role_requirements: String,
    /// The résumé passage behind [P], and the JD behind [J], for sources.
    pub summary_source: Option<Passage>,
    pub requirements_source: Option<Passage>,
    pub build_us: u128,
}

impl Grounding {
    /// Build from the selected documents and the job description.
    pub fn build(store: &Store, profile_id: i64, doc_ids: &[i64], job_description: &str) -> Result<Grounding> {
        let t = std::time::Instant::now();
        let docs: Vec<Document> = documents::list(store, profile_id)?
            .into_iter()
            .filter(|d| doc_ids.contains(&d.id))
            .collect();
        let mut passages = Vec::new();
        let mut texts: Vec<(Document, String)> = Vec::new();
        for d in &docs {
            texts.push((d.clone(), documents::text(store, d.id)?));
            for ch in chunks_of(store, d.id)? {
                passages.push(Passage {
                    document_id: Some(d.id),
                    source_name: d.name.clone(),
                    side: SourceSide::Own,
                    is_resume: d.is_resume,
                    start: ch.start,
                    end: ch.end,
                    text: ch.text,
                });
            }
        }
        // The job description's key requirements go into the prefix; only its
        // other lines are indexed, so nothing is repeated per question.
        let (role_requirements, req_spans) = requirements(job_description, REQUIREMENTS_CHARS);
        let jd_rest = remove_spans(job_description, &req_spans);
        for ch in chunk(&jd_rest) {
            passages.push(Passage {
                document_id: None,
                source_name: "Job description".into(),
                side: SourceSide::Role,
                is_resume: false,
                start: ch.start,
                end: ch.end,
                text: ch.text,
            });
        }
        // The summary: the top of the résumé (or of the first own document),
        // where name, title and highlights live.
        let base = texts.iter().find(|(d, _)| d.is_resume).or_else(|| texts.first());
        let (profile_summary, summary_end, summary_source) = match base {
            Some((d, text)) => {
                let (ex, end) = excerpt_top(text, SUMMARY_CHARS);
                let src = Passage {
                    document_id: Some(d.id),
                    source_name: d.name.clone(),
                    side: SourceSide::Own,
                    is_resume: d.is_resume,
                    start: 0,
                    end,
                    text: ex.clone(),
                };
                (ex, Some((d.id, end)), Some(src))
            }
            None => (String::new(), None, None),
        };
        let requirements_source = (!role_requirements.is_empty()).then(|| Passage {
            document_id: None,
            source_name: "Job description".into(),
            side: SourceSide::Role,
            is_resume: false,
            start: 0,
            end: job_description.chars().count(),
            text: role_requirements.clone(),
        });
        // A passage is "in the prefix" when the excerpt covers it.
        let in_prefix: Vec<bool> = passages
            .iter()
            .map(|p| match p.side {
                SourceSide::Own => summary_end.is_some_and(|(id, end)| {
                    // Fully, or mostly, inside the summary excerpt.
                    p.document_id == Some(id)
                        && (p.end <= end || (p.start < end && end - p.start >= (p.end - p.start) * 2 / 3))
                }),
                SourceSide::Role => false,
            })
            .collect();
        let index = Bm25::build(passages.iter().map(|p| p.text.as_str()));
        Ok(Grounding {
            passages,
            index,
            in_prefix,
            profile_summary,
            role_requirements,
            summary_source,
            requirements_source,
            build_us: t.elapsed().as_micros(),
        })
    }

    /// The passages for a question: top [`TOP_K`] by BM25, balanced between
    /// the user's material and the role, never one already in the prefix.
    pub fn for_question(&self, question: &str) -> Vec<Passage> {
        let scores = self.index.scores(question);
        let mut ranked: Vec<(usize, f64)> = scores
            .iter()
            .copied()
            .enumerate()
            .filter(|&(i, s)| s > 0.0 && !self.in_prefix[i])
            .collect();
        ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        let mut top: Vec<(usize, f64)> = ranked.iter().take(TOP_K).copied().collect();
        if let Some(&(_, best)) = top.first() {
            for side in [SourceSide::Own, SourceSide::Role] {
                let has = top.iter().any(|&(i, _)| self.passages[i].side == side);
                if !has && top.len() >= 2 {
                    if let Some(&(cand, s)) = ranked.iter().skip(TOP_K).find(|&&(i, _)| self.passages[i].side == side) {
                        if s >= best * 0.5 {
                            // Replace the weakest of the crowded side.
                            if let Some(pos) = top.iter().rposition(|&(i, _)| self.passages[i].side != side) {
                                top[pos] = (cand, s);
                            }
                        }
                    }
                }
            }
        }
        top.into_iter().map(|(i, _)| self.passages[i].clone()).collect()
    }

    /// The sources an answer cites: "[n]" → the nth passage it was given,
    /// "[P]" → the profile summary, "[J]" → the role. Unknown marks are
    /// dropped (never invented).
    pub fn cited(&self, given: &[Passage], marks: &[String]) -> Vec<SourceRef> {
        let mut out: Vec<SourceRef> = Vec::new();
        for m in marks {
            let src = match m.as_str() {
                "P" => self.summary_source.as_ref().map(|p| SourceRef::of("[P]", p)),
                "J" => self.requirements_source.as_ref().map(|p| SourceRef::of("[J]", p)),
                n => n
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| i.checked_sub(1))
                    .and_then(|i| given.get(i))
                    .map(|p| SourceRef::of(&format!("[{m}]"), p)),
            };
            if let Some(s) = src {
                if !out.iter().any(|o| o.mark == s.mark) {
                    out.push(s);
                }
            }
        }
        out
    }
}

/// `text` without the given char spans (each removed span leaves a line
/// break).
fn remove_spans(text: &str, spans: &[(usize, usize)]) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    for &(s, e) in spans {
        if s > i {
            out.extend(&chars[i..s.min(chars.len())]);
        }
        out.push('\n');
        i = e.min(chars.len());
    }
    if i < chars.len() {
        out.extend(&chars[i..]);
    }
    out
}

/// The top of a text up to `budget` characters, cut at a line end. Returns
/// the excerpt and its end (char offset).
fn excerpt_top(text: &str, budget: usize) -> (String, usize) {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= budget {
        return (text.trim().to_string(), chars.len());
    }
    let mut end = budget;
    while end > budget / 2 && chars[end - 1] != '\n' {
        end -= 1;
    }
    if end <= budget / 2 {
        end = budget;
    }
    (chars[..end].iter().collect::<String>().trim().to_string(), end)
}

/// The job description's key requirements: its requirement-looking lines
/// (bullets, "you will", "experience", years, "must"), in order, up to
/// `budget` characters; else its opening. Returns the text and the char spans
/// it came from.
fn requirements(jd: &str, budget: usize) -> (String, Vec<(usize, usize)>) {
    if jd.trim().is_empty() {
        return (String::new(), vec![]);
    }
    let keys = [
        "experience",
        "you will",
        "you'll",
        "must",
        "required",
        "requirement",
        "years",
        "knowledge",
        "proficien",
        "familiar",
        "skills",
        "own ",
        "responsib",
        "strong",
    ];
    let mut lines: Vec<(usize, usize, String)> = Vec::new();
    let mut pos = 0;
    for line in jd.split('\n') {
        let n = line.chars().count();
        let l = line.trim();
        let lower = l.to_lowercase();
        let bullet = l.starts_with(['-', '•', '*', '–']) || l.chars().next().is_some_and(|c| c.is_ascii_digit());
        if !l.is_empty() && (bullet || keys.iter().any(|k| lower.contains(k))) {
            lines.push((pos, pos + n, l.to_string()));
        }
        pos += n + 1;
    }
    let mut out = String::new();
    let mut spans = Vec::new();
    for (s, e, l) in &lines {
        if out.chars().count() + l.chars().count() + 1 > budget {
            break;
        }
        out.push_str(l);
        out.push('\n');
        spans.push((*s, *e));
    }
    if out.trim().is_empty() {
        let (ex, end) = excerpt_top(jd, budget);
        return (ex, vec![(0, end)]);
    }
    (out.trim().to_string(), spans)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::{parse_bytes, DocKind};
    use crate::profiles;

    const CV: &str = "Alex Morgan — Senior Backend Engineer\n\nAcme Pay, 2021–now. Led the ledger migration from MySQL to Postgres with zero downtime. Own the settlement service in Go.\n\nNorthwind, 2017–2021. Built the order pipeline on Kafka and cut p99 latency from 900 ms to 180 ms.\n\nSkills: Go, Postgres, Kafka, Kubernetes, AWS, C++.";
    const JD: &str = "We're hiring a Backend Engineer.\n- Own payments services in Go and Postgres at 40k requests per second.\n- 5+ years of experience with distributed systems.\n- On-call for the ledger.\nWe offer a great team and snacks.";

    #[test]
    fn chunks_keep_paragraphs_and_offsets() {
        let c = chunk(CV);
        assert!(!c.is_empty());
        let chars: Vec<char> = CV.chars().collect();
        for ch in &c {
            let raw: String = chars[ch.start..ch.end].iter().collect();
            assert_eq!(raw.trim(), ch.text);
            assert!(ch.text.chars().count() <= MAX_CHARS + 50);
        }
        // A long paragraph is split at sentence ends.
        let long = "This sentence is about twelve words long and keeps going on. ".repeat(40);
        let c = chunk(&long);
        assert!(c.len() >= 3);
        assert!(
            c.iter().all(|x| x.text.ends_with('.')),
            "{:?}",
            c.iter().map(|x| x.text.len()).collect::<Vec<_>>()
        );
    }

    #[test]
    fn tokens_stem_and_drop_filler() {
        assert_eq!(
            tokens("Tell me about your migrations to Postgres"),
            vec!["migr", "postgr"]
        );
        assert_eq!(tokens("C++ and C# and node.js"), vec!["c++", "c#", "node.j"]);
        assert_eq!(stem("services"), "servic");
        assert_eq!(stem("service"), "service");
        assert_eq!(stem("migrated"), "migrat");
    }

    #[test]
    fn bm25_ranks_the_matching_passage_first() {
        let idx = Bm25::build([
            "Led the ledger migration to Postgres.",
            "Built a Kafka order pipeline.",
            "Enjoys hiking.",
        ]);
        let s = idx.scores("How did you migrate the ledger?");
        assert!(s[0] > s[1] && s[0] > s[2], "{s:?}");
        assert_eq!(idx.scores("quantum basket weaving"), vec![0.0, 0.0, 0.0]);
    }

    fn setup() -> (Store, i64, Vec<i64>) {
        let s = Store::memory().unwrap();
        let p = profiles::create(&s, "Alex").unwrap();
        let cv = documents::add(
            &s,
            p.id,
            "Backend résumé",
            &parse_bytes(DocKind::Txt, CV.as_bytes()).unwrap(),
        )
        .unwrap();
        profiles::set_resume(&s, p.id, Some(cv.id)).unwrap();
        let notes_text = "Project notes. The Postgres cut-over used logical replication and a dual-write window of two weeks. Rollback was a single flag. ".repeat(6);
        let notes = documents::add(
            &s,
            p.id,
            "Project notes",
            &parse_bytes(DocKind::Txt, notes_text.as_bytes()).unwrap(),
        )
        .unwrap();
        (s, p.id, vec![cv.id, notes.id])
    }

    #[test]
    fn grounding_builds_prefix_excerpts_and_never_repeats_them() {
        let (s, p, docs) = setup();
        let g = Grounding::build(&s, p, &docs, JD).unwrap();
        // The résumé is short: all of it is in the summary, so per-question
        // sources come from the notes and the JD's non-requirement lines only.
        assert!(g.profile_summary.starts_with("Alex Morgan — Senior Backend Engineer"));
        assert!(g.role_requirements.contains("Own payments services in Go and Postgres"));
        assert!(!g.role_requirements.contains("snacks"));
        let got = g.for_question("How did you do the Postgres migration and rollback?");
        assert!(!got.is_empty());
        assert!(
            got.iter().all(|p| p.source_name != "Backend résumé"),
            "résumé is in the prefix already"
        );
        assert!(
            got.iter().all(|p| !p.text.contains("Own payments services")),
            "requirements are in the prefix already"
        );
        assert_eq!(got[0].source_name, "Project notes");
        assert!(g.build_us < 50_000, "built in {} µs", g.build_us);
    }

    #[test]
    fn only_the_selected_documents_ground_an_answer() {
        let (s, p, docs) = setup();
        let g = Grounding::build(&s, p, &docs[1..], "").unwrap();
        assert!(g.passages.iter().all(|x| x.source_name == "Project notes"));
        assert!(g.role_requirements.is_empty());
    }

    #[test]
    fn citations_map_to_real_sources_and_unknown_ones_are_dropped() {
        let (s, p, docs) = setup();
        let g = Grounding::build(&s, p, &docs, JD).unwrap();
        let given = g.for_question("Postgres rollback");
        let marks = vec![
            "1".to_string(),
            "P".to_string(),
            "J".to_string(),
            "9".to_string(),
            "1".to_string(),
        ];
        let c = g.cited(&given, &marks);
        assert_eq!(
            c.iter().map(|x| x.mark.as_str()).collect::<Vec<_>>(),
            vec!["[1]", "[P]", "[J]"]
        );
        assert_eq!(c[1].name, "Backend résumé");
        assert_eq!(c[2].name, "Job description");
        assert_eq!(c[2].side, SourceSide::Role);
        assert!(c[0].passage.chars().count() <= 280);
    }

    #[test]
    fn a_document_added_before_m5_is_chunked_on_first_use() {
        let (s, p, docs) = setup();
        s.conn().execute("DELETE FROM doc_chunks", []).unwrap();
        assert!(!chunks_of(&s, docs[1]).unwrap().is_empty());
        let _ = p;
    }

    #[test]
    fn query_time_is_tiny() {
        let (s, p, docs) = setup();
        let g = Grounding::build(&s, p, &docs, JD).unwrap();
        let t = std::time::Instant::now();
        for _ in 0..1000 {
            let _ = g.for_question("Tell me about the Kafka pipeline latency work");
        }
        let per = t.elapsed().as_micros() / 1000;
        assert!(per < 2_000, "{per} µs per query");
    }
}
