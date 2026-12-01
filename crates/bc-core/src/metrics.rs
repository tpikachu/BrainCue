//! Per-question timing records (PLAN §5 `metrics`), as 2.x `metrics/latency.ts`:
//! timings and the answer's path only — never question or answer text, so a
//! metrics export can't leak the conversation. M5 fills it from the answer
//! engine; M1 has the record and its storage.

use crate::store::Store;
use crate::Result;
use rusqlite::params;
use serde::Serialize;

/// Where an answer came from (PLAN §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub enum AnswerPath {
    /// A prepared answer matched after the question ended.
    Prepared,
    /// A prepared answer matched while the question was still being asked.
    EarlyMatch,
    /// A request started before the question ended, and kept.
    Speculative,
    /// A request started after the question ended.
    Fresh,
}

impl AnswerPath {
    pub fn as_str(self) -> &'static str {
        match self {
            AnswerPath::Prepared => "prepared",
            AnswerPath::EarlyMatch => "early_match",
            AnswerPath::Speculative => "speculative",
            AnswerPath::Fresh => "fresh",
        }
    }
}

/// One answer's timing. Milliseconds on a monotonic clock; no text fields by
/// construction.
#[derive(Clone, Debug, Serialize)]
pub struct LatencyRecord {
    pub session_id: Option<i64>,
    pub path: AnswerPath,
    pub question_end_ms: Option<i64>,
    pub first_sentence_ms: Option<i64>,
    /// Extra timings (provider first byte, …), numbers only.
    pub detail: serde_json::Map<String, serde_json::Value>,
}

pub fn record(store: &Store, r: &LatencyRecord) -> Result<()> {
    let detail: serde_json::Map<String, serde_json::Value> = r
        .detail
        .iter()
        .filter(|(_, v)| v.is_number())
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    store.conn().execute(
        "INSERT INTO latency (session_id, path, question_end_ms, first_sentence_ms, detail_json) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![r.session_id, r.path.as_str(), r.question_end_ms, r.first_sentence_ms, serde_json::Value::Object(detail).to_string()],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_keep_numbers_and_drop_any_text() {
        let s = Store::memory().unwrap();
        let mut detail = serde_json::Map::new();
        detail.insert("provider_first_byte_ms".into(), 812.into());
        detail.insert("question".into(), "tell me about yourself".into()); // must not be stored
        record(
            &s,
            &LatencyRecord {
                session_id: None,
                path: AnswerPath::Fresh,
                question_end_ms: Some(1000),
                first_sentence_ms: Some(2400),
                detail,
            },
        )
        .unwrap();
        let (path, json): (String, String) = s
            .conn()
            .query_row("SELECT path, detail_json FROM latency", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(path, "fresh");
        assert!(json.contains("provider_first_byte_ms"));
        assert!(!json.contains("tell me"), "text leaked into metrics: {json}");
    }
}
