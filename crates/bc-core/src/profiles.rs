//! Profiles (PLAN §3): a name and its documents. Deleting a profile deletes
//! its documents and sessions (foreign keys cascade).

use crate::store::Store;
use crate::{CoreError, Result};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use ts_rs::TS;

pub const MAX_NAME: usize = 80;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub struct Profile {
    #[ts(type = "number")]
    pub id: i64,
    pub name: String,
    /// Up to two letters for the avatar ("Alex Morgan" → "AM").
    pub initials: String,
    pub documents: u32,
    #[ts(type = "number | null")]
    pub resume_doc_id: Option<i64>,
}

/// Trimmed, non-empty, at most [`MAX_NAME`] characters.
pub fn clean_name(name: &str) -> Result<String> {
    let n = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if n.is_empty() {
        return Err(CoreError::Invalid("Enter a name.".into()));
    }
    if n.chars().count() > MAX_NAME {
        return Err(CoreError::Invalid(format!("Names are at most {MAX_NAME} characters.")));
    }
    Ok(n)
}

pub fn initials(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let pick = match words.as_slice() {
        [] => vec![],
        [one] => vec![*one],
        [first, .., last] => vec![*first, *last],
    };
    pick.iter()
        .filter_map(|w| w.chars().next())
        .flat_map(|c| c.to_uppercase())
        .collect()
}

pub fn create(store: &Store, name: &str) -> Result<Profile> {
    let name = clean_name(name)?;
    store
        .conn()
        .execute("INSERT INTO profiles (name) VALUES (?1)", params![name])?;
    get(store, store.conn().last_insert_rowid())
}

pub fn get(store: &Store, id: i64) -> Result<Profile> {
    store
        .conn()
        .query_row(
            "SELECT p.id, p.name, p.resume_doc_id,
                    (SELECT COUNT(*) FROM documents d WHERE d.profile_id = p.id)
             FROM profiles p WHERE p.id = ?1",
            params![id],
            row,
        )
        .optional()?
        .ok_or(CoreError::NotFound("profile"))
}

pub fn list(store: &Store) -> Result<Vec<Profile>> {
    let mut st = store.conn().prepare(
        "SELECT p.id, p.name, p.resume_doc_id,
                (SELECT COUNT(*) FROM documents d WHERE d.profile_id = p.id)
         FROM profiles p ORDER BY p.id",
    )?;
    let v = st.query_map([], row)?.collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(v)
}

fn row(r: &rusqlite::Row) -> rusqlite::Result<Profile> {
    let name: String = r.get(1)?;
    Ok(Profile {
        id: r.get(0)?,
        initials: initials(&name),
        name,
        resume_doc_id: r.get(2)?,
        documents: r.get(3)?,
    })
}

pub fn rename(store: &Store, id: i64, name: &str) -> Result<Profile> {
    let name = clean_name(name)?;
    let n = store
        .conn()
        .execute("UPDATE profiles SET name = ?1 WHERE id = ?2", params![name, id])?;
    if n == 0 {
        return Err(CoreError::NotFound("profile"));
    }
    get(store, id)
}

/// Deletes the profile with its documents and sessions.
pub fn delete(store: &Store, id: i64) -> Result<()> {
    let n = store
        .conn()
        .execute("DELETE FROM profiles WHERE id = ?1", params![id])?;
    if n == 0 {
        return Err(CoreError::NotFound("profile"));
    }
    Ok(())
}

pub fn set_resume(store: &Store, id: i64, doc: Option<i64>) -> Result<()> {
    store
        .conn()
        .execute("UPDATE profiles SET resume_doc_id = ?1 WHERE id = ?2", params![doc, id])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_list_rename_delete() {
        let s = Store::memory().unwrap();
        let a = create(&s, "  Alex   Morgan ").unwrap();
        assert_eq!(a.name, "Alex Morgan");
        assert_eq!(a.initials, "AM");
        assert_eq!(a.documents, 0);
        let b = create(&s, "Work meetings").unwrap();
        assert_eq!(
            list(&s).unwrap().iter().map(|p| p.id).collect::<Vec<_>>(),
            vec![a.id, b.id]
        );
        assert_eq!(rename(&s, b.id, "Work").unwrap().name, "Work");
        delete(&s, a.id).unwrap();
        assert_eq!(list(&s).unwrap().len(), 1);
        assert!(matches!(get(&s, a.id), Err(CoreError::NotFound(_))));
        assert!(matches!(delete(&s, a.id), Err(CoreError::NotFound(_))));
    }

    #[test]
    fn names_are_checked() {
        let s = Store::memory().unwrap();
        assert!(matches!(create(&s, "   "), Err(CoreError::Invalid(_))));
        assert!(matches!(create(&s, &"x".repeat(81)), Err(CoreError::Invalid(_))));
        assert_eq!(initials("Cher"), "C");
        assert_eq!(initials("ana maria de souza"), "AS");
        assert_eq!(initials("élodie ñ"), "ÉÑ");
    }
}
