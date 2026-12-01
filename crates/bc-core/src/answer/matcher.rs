//! Early match (PLAN §4, layer 2): match the question while it is still being
//! asked against the prepared questions, locally, from its opening words.
//!
//! **A wrong match shown is worse than a slow answer.** So a match needs
//! three things:
//! - a score of at least `threshold`;
//! - a lead of at least `margin` over the second best;
//! - at least `min_words` content words heard.
//!
//! The defaults come from the fixture sweep (`fixtures/early_match.json`,
//! results/M5.md).
//!
//! **Score:** an idf-weighted F1 between the words heard so far and a prepared
//! question.
//! - **Recall side:** how much of the prepared question has been said.
//! - **Precision side:** how much of what was said the question explains.
//! - **Rare words** that no prepared question has (say "Rust") count against a
//!   match.
//! - **Synonyms:** a few interview synonyms are folded (job/role/position,
//!   greatest/biggest, deal/handle).
//!
//! Each check is a few microseconds (measured in the tests).

use crate::grounding::stem;
use std::collections::{HashMap, HashSet};

/// The decision rule.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MatchRule {
    pub threshold: f64,
    pub margin: f64,
    pub min_words: usize,
    /// The share (by weight) of the question's DISTINCTIVE words — words no
    /// other prepared question has — that must have been heard. Stops a match
    /// on framing alone ("What is the difference between…").
    pub distinct: f64,
}

impl Default for MatchRule {
    /// Chosen from the fixture sweep: the lowest threshold with no wrong match
    /// on the fixtures, plus headroom (results/M5.md).
    fn default() -> Self {
        MatchRule {
            threshold: 0.62,
            margin: 0.12,
            min_words: 3,
            distinct: 0.6,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    /// Index into the prepared questions.
    pub index: usize,
    pub score: f64,
    pub second: f64,
    pub words: usize,
}

const STOP: &[&str] = &[
    "a",
    "an",
    "the",
    "to",
    "of",
    "and",
    "or",
    "in",
    "on",
    "at",
    "for",
    "is",
    "are",
    "be",
    "do",
    "does",
    "did",
    "you",
    "your",
    "yours",
    "i",
    "me",
    "my",
    "so",
    "can",
    "could",
    "would",
    "will",
    "just",
    "really",
    "okay",
    "ok",
    "well",
    "um",
    "uh",
    "let",
    "lets",
    "like",
    "bit",
    "some",
    "that",
    "this",
    "it",
    "its",
    "s",
    "re",
    "ve",
    "ll",
    "d",
    "go",
    "going",
    "about",
    "there",
    "then",
    "now",
    "with",
    "from",
    "as",
    "by",
    "have",
    "has",
    "had",
    "we",
    "us",
    "our",
    "say",
    "said",
    "quick",
    "one",
    "sure",
    "make",
    "start",
    "particular",
    "anything",
    "something",
];

fn synonym(w: &str) -> &str {
    match w {
        "role" | "position" => "job",
        "greatest" | "best" | "main" => "biggest",
        "deal" | "cope" | "manage" => "handle",
        "join" => "work",
        "microservic" | "servic" => "service",
        "teammate" | "colleague" | "someone" => "team",
        "resume" => "experience",
        "years" => "year",
        "forty" | "40,000" | "40k" => "40000",
        "thousand" => "",
        other => other,
    }
}

/// Matching tokens: lower-case, stemmed, filler dropped, synonyms folded.
pub fn match_tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in text
        .to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '+' || c == '#' || c == ','))
    {
        let w = raw.trim_matches(',');
        if w.is_empty() || STOP.contains(&w) {
            continue;
        }
        let st = stem(w);
        let s = synonym(&st);
        if !s.is_empty() && !STOP.contains(&s) {
            out.push(s.to_string());
        }
    }
    out
}

/// The document frequency behind an idf value.
fn df_of(idf: &HashMap<String, f64>, w: &str, n: f64) -> f64 {
    idf.get(w).map(|v| (n + 1.0) / v.exp() - 0.5).unwrap_or(0.0).round()
}

/// The prepared questions, ready to match against.
pub struct Matcher {
    questions: Vec<HashSet<String>>,
    /// Each question's distinctive words (in no other question); its rarest
    /// word when it has none.
    distinct: Vec<HashSet<String>>,
    idf: HashMap<String, f64>,
    /// Weight for a word no prepared question has.
    unseen: f64,
    pub rule: MatchRule,
}

impl Matcher {
    pub fn new<'a>(questions: impl IntoIterator<Item = &'a str>, rule: MatchRule) -> Matcher {
        let questions: Vec<HashSet<String>> = questions
            .into_iter()
            .map(|q| match_tokens(q).into_iter().collect())
            .collect();
        let n = questions.len().max(1) as f64;
        let mut df: HashMap<String, f64> = HashMap::new();
        for q in &questions {
            for w in q {
                *df.entry(w.clone()).or_default() += 1.0;
            }
        }
        let idf: HashMap<String, f64> = df
            .into_iter()
            .map(|(w, d)| (w, ((n + 1.0) / (d + 0.5)).ln().max(0.05)))
            .collect();
        let unseen = ((n + 1.0) / 0.5).ln();
        let distinct = questions
            .iter()
            .map(|q| {
                let d: HashSet<String> = q.iter().filter(|w| df_of(&idf, w, n) <= 1.0).cloned().collect();
                if d.is_empty() {
                    q.iter()
                        .max_by(|a, b| idf[*a].partial_cmp(&idf[*b]).unwrap())
                        .into_iter()
                        .cloned()
                        .collect()
                } else {
                    d
                }
            })
            .collect();
        Matcher {
            questions,
            distinct,
            idf,
            unseen,
            rule,
        }
    }

    pub fn len(&self) -> usize {
        self.questions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.questions.is_empty()
    }

    fn w(&self, t: &str) -> f64 {
        *self.idf.get(t).unwrap_or(&self.unseen)
    }

    /// Every prepared question's score for the text heard so far.
    pub fn scores(&self, heard: &str) -> (Vec<f64>, usize) {
        let q: HashSet<String> = match_tokens(heard).into_iter().collect();
        let qw: f64 = q.iter().map(|t| self.w(t)).sum();
        let scores = self
            .questions
            .iter()
            .map(|c| {
                if qw == 0.0 || c.is_empty() {
                    return 0.0;
                }
                let both: f64 = q.intersection(c).map(|t| self.w(t)).sum();
                let cw: f64 = c.iter().map(|t| self.w(t)).sum();
                let p = both / qw;
                let r = both / cw;
                if p + r == 0.0 {
                    0.0
                } else {
                    2.0 * p * r / (p + r)
                }
            })
            .collect();
        (scores, q.len())
    }

    /// The best prepared question if it passes the rule.
    pub fn check(&self, heard: &str) -> Option<Match> {
        let (s, words) = self.scores(heard);
        let mut best = (usize::MAX, 0.0f64);
        let mut second = 0.0f64;
        for (i, &v) in s.iter().enumerate() {
            if v > best.1 {
                second = best.1;
                best = (i, v);
            } else if v > second {
                second = v;
            }
        }
        let heard: HashSet<String> = match_tokens(heard).into_iter().collect();
        let distinct_ok = best.0 != usize::MAX && {
            let d = &self.distinct[best.0];
            let total: f64 = d.iter().map(|t| self.w(t)).sum();
            let got: f64 = d.intersection(&heard).map(|t| self.w(t)).sum();
            total == 0.0 || got / total >= self.rule.distinct - 1e-9
        };
        (best.0 != usize::MAX
            && distinct_ok
            && words >= self.rule.min_words
            && best.1 >= self.rule.threshold
            && best.1 - second >= self.rule.margin)
            .then_some(Match {
                index: best.0,
                score: best.1,
                second,
                words,
            })
    }
}

/// The fixture set and its measurement.
pub mod eval {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    pub struct Fixture {
        pub prepared: Vec<String>,
        pub spoken: Vec<Spoken>,
        pub novel: Vec<String>,
    }

    #[derive(Deserialize)]
    pub struct Spoken {
        pub text: String,
        pub expect: usize,
    }

    pub fn fixture() -> Fixture {
        serde_json::from_str(include_str!("../../fixtures/early_match.json")).expect("fixture")
    }

    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Metrics {
        pub positives: usize,
        /// Spoken variants whose right question matched (before they ended).
        pub matched: usize,
        /// Spoken variants where a WRONG question was shown at any prefix.
        pub wrong_on_positives: usize,
        pub negatives: usize,
        /// Novel questions where any prepared question was shown.
        pub wrong_on_negatives: usize,
        /// Words heard when the right match first showed, per match.
        pub words_to_match: Vec<usize>,
        /// Words in each matched utterance (to see how early it was).
        pub words_total: Vec<usize>,
        pub max_check_us: f64,
    }

    impl Metrics {
        pub fn match_rate(&self) -> f64 {
            self.matched as f64 / self.positives.max(1) as f64
        }
        pub fn wrong_rate(&self) -> f64 {
            (self.wrong_on_positives + self.wrong_on_negatives) as f64 / (self.positives + self.negatives).max(1) as f64
        }
        pub fn median_words(&self) -> f64 {
            median(&self.words_to_match)
        }
        /// The share of the question still unsaid when it matched (median).
        pub fn median_early_share(&self) -> f64 {
            let v: Vec<f64> = self
                .words_to_match
                .iter()
                .zip(&self.words_total)
                .map(|(&w, &t)| 1.0 - w as f64 / t.max(1) as f64)
                .collect();
            medianf(&v)
        }
    }

    fn median(v: &[usize]) -> f64 {
        let mut v = v.to_vec();
        v.sort();
        if v.is_empty() {
            return 0.0;
        }
        let m = v.len() / 2;
        if v.len() % 2 == 1 {
            v[m] as f64
        } else {
            (v[m - 1] + v[m]) as f64 / 2.0
        }
    }

    fn medianf(v: &[f64]) -> f64 {
        let mut v = v.to_vec();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        if v.is_empty() {
            return 0.0;
        }
        v[v.len() / 2]
    }

    /// Feed every spoken line word by word; the engine replaces a match when
    /// a later prefix matches something else, so any wrong match shown at any
    /// prefix counts.
    pub fn run(f: &Fixture, rule: MatchRule) -> Metrics {
        let m = Matcher::new(f.prepared.iter().map(String::as_str), rule);
        let mut out = Metrics {
            positives: f.spoken.len(),
            negatives: f.novel.len(),
            ..Metrics::default()
        };
        let prefixes = |text: &str| -> Vec<String> {
            let words: Vec<&str> = text.split_whitespace().collect();
            (1..=words.len()).map(|n| words[..n].join(" ")).collect()
        };
        for s in &f.spoken {
            let mut wrong = false;
            let mut hit = None;
            let ps = prefixes(&s.text);
            for (n, p) in ps.iter().enumerate() {
                let t = std::time::Instant::now();
                let r = m.check(p);
                out.max_check_us = out.max_check_us.max(t.elapsed().as_secs_f64() * 1e6);
                match r {
                    Some(x) if x.index == s.expect => {
                        hit.get_or_insert(n + 1);
                    }
                    Some(_) => wrong = true,
                    None => {}
                }
            }
            if wrong {
                out.wrong_on_positives += 1;
            } else if let Some(n) = hit {
                out.matched += 1;
                out.words_to_match.push(n);
                out.words_total.push(ps.len());
            }
        }
        for q in &f.novel {
            if prefixes(q).iter().any(|p| m.check(p).is_some()) {
                out.wrong_on_negatives += 1;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::eval::*;
    use super::*;

    #[test]
    fn tokens_fold_filler_and_synonyms() {
        assert_eq!(
            match_tokens("So, what would you say is your greatest strength?"),
            vec!["what", "biggest", "strength"]
        );
        assert_eq!(
            match_tokens("Why leave your current role"),
            vec!["why", "leave", "current", "job"]
        );
    }

    #[test]
    fn a_partial_question_matches_its_prepared_question() {
        let f = fixture();
        let m = Matcher::new(f.prepared.iter().map(String::as_str), MatchRule::default());
        let hit = m.check("How would you make sure a payments API is idempotent").unwrap();
        assert_eq!(hit.index, 12);
        assert!(m.check("So to start").is_none(), "too few words");
        assert!(
            m.check("Tell me about your experience with Rust").is_none(),
            "a rare word blocks a match"
        );
    }

    #[test]
    fn the_default_rule_shows_no_wrong_match_on_the_fixtures() {
        let f = fixture();
        let r = run(&f, MatchRule::default());
        assert_eq!(r.wrong_on_positives + r.wrong_on_negatives, 0, "{r:?}");
        assert!(r.match_rate() >= 0.6, "{r:?}");
        assert!(r.max_check_us < 10_000.0, "a check took {} µs", r.max_check_us);
    }

    /// The sweep behind the default (`cargo test -p bc-core sweep -- --nocapture`).
    #[test]
    fn sweep() {
        let f = fixture();
        println!(
            "threshold margin distinct | match rate | wrong rate (pos+neg) | median words | median unsaid | max µs"
        );
        for th in [0.40, 0.50, 0.55, 0.60, 0.62, 0.65, 0.70, 0.80] {
            for (mg, ds) in [(0.12, 0.0), (0.12, 0.5), (0.12, 0.6), (0.12, 1.0)] {
                let r = run(
                    &f,
                    MatchRule {
                        threshold: th,
                        margin: mg,
                        min_words: 3,
                        distinct: ds,
                    },
                );
                println!(
                    "{th:.2} {mg:.2} {ds:.1} | {}/{} = {:.0}% | {}+{} = {:.1}% | {:.1} | {:.0}% | {:.0}",
                    r.matched,
                    r.positives,
                    r.match_rate() * 100.0,
                    r.wrong_on_positives,
                    r.wrong_on_negatives,
                    r.wrong_rate() * 100.0,
                    r.median_words(),
                    r.median_early_share() * 100.0,
                    r.max_check_us
                );
            }
        }
    }
}
