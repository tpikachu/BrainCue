//! Sessions (PLAN §3): what a session is, how it was set up, and the recent
//! list. The setup sheet is prefilled from the profile's last session of the
//! same kind.

use crate::store::Store;
use crate::{CoreError, Result};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub const MAX_JD: usize = 8_000;
pub const MAX_FIELD: usize = 120;
pub const MAX_PROMPT: usize = 4_000;

/// The Start card's session types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub enum SessionKind {
    Interview,
    /// Mock practice: shown but disabled until M7.
    Mock,
    Coding,
    Meeting,
    Assessment,
}

impl SessionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            SessionKind::Interview => "interview",
            SessionKind::Mock => "mock",
            SessionKind::Coding => "coding",
            SessionKind::Meeting => "meeting",
            SessionKind::Assessment => "assessment",
        }
    }
    pub fn parse(s: &str) -> Option<SessionKind> {
        Some(match s {
            "interview" => SessionKind::Interview,
            "mock" => SessionKind::Mock,
            "coding" => SessionKind::Coding,
            "meeting" => SessionKind::Meeting,
            "assessment" => SessionKind::Assessment,
            _ => return None,
        })
    }
    /// As the picker and the recent list say it.
    pub fn label(self) -> &'static str {
        match self {
            SessionKind::Interview => "Interview · Live",
            SessionKind::Mock => "Interview · Mock practice",
            SessionKind::Coding => "Interview · Live coding",
            SessionKind::Meeting => "Meeting",
            SessionKind::Assessment => "Online assessment",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub enum Scenario {
    General,
    SoftwareEngineering,
    SystemDesign,
    ProductManager,
    Consultant,
    CyberSecurity,
    DataScience,
    CloudEngineering,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub enum SetupMode {
    Quick,
    Custom,
}

/// One setup sheet per kind (Mock practice has none until M7).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub enum SessionSetup {
    Interview {
        mode: SetupMode,
        scenario: Scenario,
        custom_prompt: String,
        company: String,
        position: String,
        job_description: String,
        #[ts(type = "number[]")]
        documents: Vec<i64>,
    },
    Coding {
        language: String,
        #[ts(type = "number[]")]
        documents: Vec<i64>,
    },
    Meeting {
        title: String,
        #[ts(type = "number[]")]
        documents: Vec<i64>,
    },
    Assessment {
        language: String,
    },
}

impl SessionSetup {
    pub fn kind(&self) -> SessionKind {
        match self {
            SessionSetup::Interview { .. } => SessionKind::Interview,
            SessionSetup::Coding { .. } => SessionKind::Coding,
            SessionSetup::Meeting { .. } => SessionKind::Meeting,
            SessionSetup::Assessment { .. } => SessionKind::Assessment,
        }
    }

    /// A fresh sheet for a kind with no earlier session.
    pub fn blank(kind: SessionKind, resume: Option<i64>) -> Option<SessionSetup> {
        let docs: Vec<i64> = resume.into_iter().collect();
        Some(match kind {
            SessionKind::Interview => SessionSetup::Interview {
                mode: SetupMode::Quick,
                scenario: Scenario::General,
                custom_prompt: String::new(),
                company: String::new(),
                position: String::new(),
                job_description: String::new(),
                documents: docs,
            },
            SessionKind::Coding => SessionSetup::Coding {
                language: "Python".into(),
                documents: docs,
            },
            SessionKind::Meeting => SessionSetup::Meeting {
                title: String::new(),
                documents: vec![],
            },
            SessionKind::Assessment => SessionSetup::Assessment {
                language: "Python".into(),
            },
            SessionKind::Mock => return None,
        })
    }

    /// Trims fields and checks lengths; drops document ids that aren't this
    /// profile's.
    pub fn validated(mut self, owned_docs: &[i64]) -> Result<SessionSetup> {
        fn field(s: &mut String, what: &str, max: usize) -> Result<()> {
            *s = s.trim().to_string();
            if s.chars().count() > max {
                return Err(CoreError::Invalid(format!("{what} is longer than {max} characters.")));
            }
            Ok(())
        }
        let keep = |d: &mut Vec<i64>| d.retain(|id| owned_docs.contains(id));
        match &mut self {
            SessionSetup::Interview {
                custom_prompt,
                company,
                position,
                job_description,
                documents,
                ..
            } => {
                field(company, "Company", MAX_FIELD)?;
                field(position, "Position", MAX_FIELD)?;
                field(job_description, "The job description", MAX_JD)?;
                field(custom_prompt, "The custom prompt", MAX_PROMPT)?;
                keep(documents);
            }
            SessionSetup::Coding { language, documents } => {
                field(language, "Language", MAX_FIELD)?;
                keep(documents);
            }
            SessionSetup::Meeting { title, documents } => {
                field(title, "Title", MAX_FIELD)?;
                keep(documents);
            }
            SessionSetup::Assessment { language } => field(language, "Language", MAX_FIELD)?,
        }
        Ok(self)
    }

    /// The recent list's line: "Acme · Backend Engineer", "Weekly sync", …
    pub fn title(&self) -> String {
        let join = |a: &str, b: &str| match (a.is_empty(), b.is_empty()) {
            (false, false) => format!("{a} · {b}"),
            (false, true) => a.to_string(),
            (true, false) => b.to_string(),
            (true, true) => String::new(),
        };
        let t = match self {
            SessionSetup::Interview { company, position, .. } => join(company, position),
            SessionSetup::Meeting { title, .. } => title.clone(),
            SessionSetup::Coding { language, .. } | SessionSetup::Assessment { language } => language.clone(),
        };
        if t.is_empty() {
            self.kind().label().to_string()
        } else {
            t
        }
    }

    fn scenario_name(&self) -> Option<&'static str> {
        match self {
            SessionSetup::Interview { scenario, .. } => Some(match scenario {
                Scenario::General => "general",
                Scenario::SoftwareEngineering => "software_engineering",
                Scenario::SystemDesign => "system_design",
                Scenario::ProductManager => "product_manager",
                Scenario::Consultant => "consultant",
                Scenario::CyberSecurity => "cyber_security",
                Scenario::DataScience => "data_science",
                Scenario::CloudEngineering => "cloud_engineering",
            }),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub struct SessionSummary {
    #[ts(type = "number")]
    pub id: i64,
    pub kind: SessionKind,
    pub label: String,
    pub title: String,
    /// Unix seconds.
    #[ts(type = "number")]
    pub started_at: i64,
    #[ts(type = "number | null")]
    pub ended_at: Option<i64>,
}

/// Starts a session: validates the setup against the profile's documents and
/// stores it. The live part (bar, audio, answers) is the app's.
pub fn start(store: &Store, profile_id: i64, setup: SessionSetup) -> Result<SessionSummary> {
    let owned: Vec<i64> = crate::documents::list(store, profile_id)?
        .into_iter()
        .map(|d| d.id)
        .collect();
    let setup = setup.validated(&owned)?;
    let json = serde_json::to_string(&setup).map_err(|e| CoreError::Invalid(e.to_string()))?;
    store.conn().execute(
        "INSERT INTO sessions (profile_id, kind, scenario, setup_json, title) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            profile_id,
            setup.kind().as_str(),
            setup.scenario_name(),
            json,
            setup.title()
        ],
    )?;
    get(store, store.conn().last_insert_rowid())
}

pub fn end(store: &Store, id: i64) -> Result<SessionSummary> {
    store.conn().execute(
        "UPDATE sessions SET ended_at = unixepoch() WHERE id = ?1 AND ended_at IS NULL",
        params![id],
    )?;
    get(store, id)
}

pub fn get(store: &Store, id: i64) -> Result<SessionSummary> {
    store
        .conn()
        .query_row(&format!("{SELECT} WHERE id = ?1"), params![id], row)
        .optional()?
        .ok_or(CoreError::NotFound("session"))
}

/// Newest first.
pub fn recent(store: &Store, profile_id: i64, limit: u32) -> Result<Vec<SessionSummary>> {
    let mut st = store.conn().prepare(&format!(
        "{SELECT} WHERE profile_id = ?1 ORDER BY started_at DESC, id DESC LIMIT ?2"
    ))?;
    let v = st
        .query_map(params![profile_id, limit], row)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(v)
}

/// The sheet for `kind`: the profile's last session of that kind, else a
/// blank one. Documents removed since are dropped.
pub fn prefill(store: &Store, profile_id: i64, kind: SessionKind) -> Result<Option<SessionSetup>> {
    let last: Option<String> = store
        .conn()
        .query_row(
            "SELECT setup_json FROM sessions WHERE profile_id = ?1 AND kind = ?2
             ORDER BY started_at DESC, id DESC LIMIT 1",
            params![profile_id, kind.as_str()],
            |r| r.get(0),
        )
        .optional()?;
    let owned: Vec<i64> = crate::documents::list(store, profile_id)?
        .into_iter()
        .map(|d| d.id)
        .collect();
    let resume = crate::profiles::get(store, profile_id)?.resume_doc_id;
    let parsed = last.and_then(|j| serde_json::from_str::<SessionSetup>(&j).ok());
    Ok(match parsed {
        Some(s) => Some(s.validated(&owned)?),
        None => SessionSetup::blank(kind, resume),
    })
}

const SELECT: &str = "SELECT id, kind, title, started_at, ended_at FROM sessions";

fn row(r: &rusqlite::Row) -> rusqlite::Result<SessionSummary> {
    let kind = SessionKind::parse(&r.get::<_, String>(1)?).unwrap_or(SessionKind::Interview);
    Ok(SessionSummary {
        id: r.get(0)?,
        kind,
        label: kind.label().to_string(),
        title: r.get(2)?,
        started_at: r.get(3)?,
        ended_at: r.get(4)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::{parse_bytes, DocKind};
    use crate::{documents, profiles};

    fn interview(company: &str, docs: Vec<i64>) -> SessionSetup {
        SessionSetup::Interview {
            mode: SetupMode::Quick,
            scenario: Scenario::SoftwareEngineering,
            custom_prompt: String::new(),
            company: company.into(),
            position: "Backend Engineer".into(),
            job_description: "Go and Postgres".into(),
            documents: docs,
        }
    }

    #[test]
    fn start_end_recent_and_prefill_from_the_last_of_the_same_kind() {
        let s = Store::memory().unwrap();
        let p = profiles::create(&s, "Alex").unwrap();
        let cv = documents::add(&s, p.id, "cv", &parse_bytes(DocKind::Txt, b"cv").unwrap()).unwrap();
        profiles::set_resume(&s, p.id, Some(cv.id)).unwrap();

        // Nothing yet: a blank sheet with the résumé ticked.
        match prefill(&s, p.id, SessionKind::Interview).unwrap().unwrap() {
            SessionSetup::Interview { company, documents, .. } => {
                assert_eq!(company, "");
                assert_eq!(documents, vec![cv.id]);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(prefill(&s, p.id, SessionKind::Mock).unwrap(), None);

        let a = start(&s, p.id, interview("  Acme ", vec![cv.id, 9999])).unwrap();
        assert_eq!(a.title, "Acme · Backend Engineer");
        assert_eq!(a.label, "Interview · Live");
        assert_eq!(a.ended_at, None);
        start(
            &s,
            p.id,
            SessionSetup::Meeting {
                title: "".into(),
                documents: vec![],
            },
        )
        .unwrap();
        let b = start(&s, p.id, interview("Northwind", vec![])).unwrap();
        assert!(end(&s, b.id).unwrap().ended_at.is_some());

        let r = recent(&s, p.id, 10).unwrap();
        assert_eq!(
            r.iter().map(|x| x.title.as_str()).collect::<Vec<_>>(),
            vec!["Northwind · Backend Engineer", "Meeting", "Acme · Backend Engineer"]
        );
        // The interview sheet comes back from the LAST interview, not the
        // meeting in between; the foreign document id was dropped on save.
        match prefill(&s, p.id, SessionKind::Interview).unwrap().unwrap() {
            SessionSetup::Interview { company, documents, .. } => {
                assert_eq!(company, "Northwind");
                assert!(documents.is_empty());
            }
            other => panic!("{other:?}"),
        }
        let first = get(&s, a.id).unwrap();
        assert_eq!(first.title, "Acme · Backend Engineer");
    }

    #[test]
    fn removed_documents_drop_out_of_the_prefill() {
        let s = Store::memory().unwrap();
        let p = profiles::create(&s, "Alex").unwrap();
        let d = documents::add(&s, p.id, "notes", &parse_bytes(DocKind::Txt, b"n").unwrap()).unwrap();
        start(
            &s,
            p.id,
            SessionSetup::Coding {
                language: "Go".into(),
                documents: vec![d.id],
            },
        )
        .unwrap();
        documents::remove(&s, d.id).unwrap();
        assert_eq!(
            prefill(&s, p.id, SessionKind::Coding).unwrap(),
            Some(SessionSetup::Coding {
                language: "Go".into(),
                documents: vec![]
            })
        );
    }

    #[test]
    fn limits_are_checked() {
        let s = Store::memory().unwrap();
        let p = profiles::create(&s, "Alex").unwrap();
        let mut long = interview("Acme", vec![]);
        if let SessionSetup::Interview { job_description, .. } = &mut long {
            *job_description = "x".repeat(MAX_JD + 1);
        }
        assert!(matches!(start(&s, p.id, long), Err(CoreError::Invalid(_))));
        assert!(recent(&s, p.id, 10).unwrap().is_empty());
    }
}
