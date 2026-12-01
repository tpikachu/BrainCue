//! A profile's documents (PLAN §3): parsed text stored per profile, on this
//! machine only. Parsing itself is [`crate::docs`]; this is the store side.

use crate::docs::{DocKind, Parsed};
use crate::store::Store;
use crate::{CoreError, Result};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use ts_rs::TS;

pub const MAX_NAME: usize = 120;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub struct Document {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number")]
    pub profile_id: i64,
    pub name: String,
    pub kind: DocKind,
    #[ts(type = "number")]
    pub bytes: u64,
    pub chars: u32,
    /// The text was cut at the stored-text limit.
    pub truncated: bool,
    /// The profile's default résumé (set at first run).
    pub is_resume: bool,
}

/// The name shown for a file: its stem, tidied ("cv_2026-final.pdf" →
/// "cv 2026-final").
pub fn display_name(file_name: &str) -> String {
    let stem = std::path::Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(file_name);
    let n = stem.replace('_', " ");
    let n = n.split_whitespace().collect::<Vec<_>>().join(" ");
    let n: String = n.chars().take(MAX_NAME).collect();
    if n.is_empty() {
        "Untitled".into()
    } else {
        n
    }
}

pub fn add(store: &Store, profile_id: i64, name: &str, p: &Parsed) -> Result<Document> {
    let name = clean(name)?;
    store.conn().execute(
        "INSERT INTO documents (profile_id, name, kind, text, bytes, chars, truncated)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            profile_id,
            name,
            p.kind.as_str(),
            p.text,
            p.bytes as i64,
            p.chars,
            p.truncated
        ],
    )?;
    let id = store.conn().last_insert_rowid();
    // The local index's passages, and a hash for prepared-set keys (M5).
    store.conn().execute(
        "UPDATE documents SET content_hash = ?1 WHERE id = ?2",
        params![content_hash(&p.text), id],
    )?;
    crate::grounding::store_chunks(store, id, &p.text)?;
    get(store, id)
}

/// A short hex SHA-256 of a text (part of prepared-set keys).
pub fn content_hash(text: &str) -> String {
    use sha2::{Digest, Sha256};
    let d = Sha256::digest(text.as_bytes());
    d.iter().take(16).map(|b| format!("{b:02x}")).collect()
}

/// The stored hash of a document's text.
pub fn hash_of(store: &Store, id: i64) -> Result<String> {
    let h: String = store
        .conn()
        .query_row("SELECT content_hash FROM documents WHERE id = ?1", params![id], |r| {
            r.get(0)
        })
        .optional()?
        .ok_or(CoreError::NotFound("document"))?;
    if h.is_empty() {
        // Added before M5: hash it now.
        let h = content_hash(&text(store, id)?);
        store
            .conn()
            .execute("UPDATE documents SET content_hash = ?1 WHERE id = ?2", params![h, id])?;
        return Ok(h);
    }
    Ok(h)
}

pub fn get(store: &Store, id: i64) -> Result<Document> {
    store
        .conn()
        .query_row(&format!("{SELECT} WHERE d.id = ?1"), params![id], row)
        .optional()?
        .ok_or(CoreError::NotFound("document"))
}

pub fn list(store: &Store, profile_id: i64) -> Result<Vec<Document>> {
    let mut st = store
        .conn()
        .prepare(&format!("{SELECT} WHERE d.profile_id = ?1 ORDER BY d.id"))?;
    let v = st
        .query_map(params![profile_id], row)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(v)
}

/// The stored text (for answers later; never sent to the UI in bulk).
pub fn text(store: &Store, id: i64) -> Result<String> {
    store
        .conn()
        .query_row("SELECT text FROM documents WHERE id = ?1", params![id], |r| r.get(0))
        .optional()?
        .ok_or(CoreError::NotFound("document"))
}

pub fn rename(store: &Store, id: i64, name: &str) -> Result<Document> {
    let name = clean(name)?;
    if store
        .conn()
        .execute("UPDATE documents SET name = ?1 WHERE id = ?2", params![name, id])?
        == 0
    {
        return Err(CoreError::NotFound("document"));
    }
    get(store, id)
}

pub fn remove(store: &Store, id: i64) -> Result<()> {
    if store
        .conn()
        .execute("DELETE FROM documents WHERE id = ?1", params![id])?
        == 0
    {
        return Err(CoreError::NotFound("document"));
    }
    Ok(())
}

const SELECT: &str = "SELECT d.id, d.profile_id, d.name, d.kind, d.bytes, d.chars, d.truncated,
        COALESCE(p.resume_doc_id = d.id, 0)
   FROM documents d JOIN profiles p ON p.id = d.profile_id";

fn row(r: &rusqlite::Row) -> rusqlite::Result<Document> {
    let kind: String = r.get(3)?;
    Ok(Document {
        id: r.get(0)?,
        profile_id: r.get(1)?,
        name: r.get(2)?,
        kind: DocKind::parse(&kind).unwrap_or(DocKind::Txt),
        bytes: r.get::<_, i64>(4)? as u64,
        chars: r.get(5)?,
        truncated: r.get(6)?,
        is_resume: r.get(7)?,
    })
}

fn clean(name: &str) -> Result<String> {
    let n = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if n.is_empty() {
        return Err(CoreError::Invalid("Enter a name.".into()));
    }
    if n.chars().count() > MAX_NAME {
        return Err(CoreError::Invalid(format!("Names are at most {MAX_NAME} characters.")));
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::{parse_bytes, DocKind};
    use crate::profiles;

    fn txt(s: &str) -> Parsed {
        parse_bytes(DocKind::Txt, s.as_bytes()).unwrap()
    }

    #[test]
    fn add_list_rename_remove_and_the_resume_flag() {
        let s = Store::memory().unwrap();
        let p = profiles::create(&s, "Alex").unwrap();
        let other = profiles::create(&s, "Work").unwrap();
        let a = add(&s, p.id, "résumé 2026", &txt("Go, Postgres")).unwrap();
        let b = add(&s, p.id, "notes", &txt("payments migration")).unwrap();
        add(&s, other.id, "agenda", &txt("weekly")).unwrap();
        assert_eq!(a.chars, 12);
        assert!(!a.is_resume);
        profiles::set_resume(&s, p.id, Some(a.id)).unwrap();
        let l = list(&s, p.id).unwrap();
        assert_eq!(
            l.iter().map(|d| (d.name.as_str(), d.is_resume)).collect::<Vec<_>>(),
            vec![("résumé 2026", true), ("notes", false)]
        );
        assert_eq!(profiles::get(&s, p.id).unwrap().documents, 2);
        assert_eq!(text(&s, b.id).unwrap(), "payments migration");
        assert_eq!(rename(&s, b.id, "  Project   notes ").unwrap().name, "Project notes");
        remove(&s, a.id).unwrap();
        // Removing the résumé clears the profile's pointer (ON DELETE SET NULL).
        assert_eq!(profiles::get(&s, p.id).unwrap().resume_doc_id, None);
        assert!(matches!(remove(&s, a.id), Err(CoreError::NotFound(_))));
        assert!(matches!(rename(&s, b.id, " "), Err(CoreError::Invalid(_))));
    }

    #[test]
    fn deleting_a_profile_deletes_its_documents() {
        let s = Store::memory().unwrap();
        let p = profiles::create(&s, "Alex").unwrap();
        let d = add(&s, p.id, "cv", &txt("x")).unwrap();
        profiles::delete(&s, p.id).unwrap();
        assert!(matches!(get(&s, d.id), Err(CoreError::NotFound(_))));
    }

    #[test]
    fn display_names() {
        assert_eq!(display_name("cv_2026-final.pdf"), "cv 2026-final");
        assert_eq!(display_name("Alex Morgan — résumé.docx"), "Alex Morgan — résumé");
        assert_eq!(display_name(".pdf"), ".pdf");
        assert_eq!(display_name("___.txt"), "Untitled");
    }
}
