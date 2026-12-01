//! SQLite store (PLAN §5 `store`): profiles, documents, sessions, turns,
//! answers, prepared answers, settings, secrets and latency records.
//!
//! Migrations are plain SQL, embedded and applied in order on open
//! (`PRAGMA user_version` tracks the schema). Add a migration; never edit an
//! applied one.

use crate::Result;
use rusqlite::{params, Connection, OptionalExtension};
use rusqlite_migration::{Migrations, M};
use std::path::Path;

/// The schema, in order. M1 creates every table the plan names; later
/// milestones add columns through new migrations.
fn migrations() -> Migrations<'static> {
    Migrations::new(vec![
        M::up(include_str!("../migrations/0001_init.sql")),
        M::up(include_str!("../migrations/0002_home.sql")),
        M::up(include_str!("../migrations/0003_answers.sql")),
    ])
}

pub struct Store {
    conn: Connection,
}

impl Store {
    /// Open (creating if needed) and migrate.
    pub fn open(path: &Path) -> Result<Store> {
        let mut conn = Connection::open(path)?;
        Self::prepare(&mut conn)?;
        Ok(Store { conn })
    }

    /// An in-memory store (tests).
    pub fn memory() -> Result<Store> {
        let mut conn = Connection::open_in_memory()?;
        Self::prepare(&mut conn)?;
        Ok(Store { conn })
    }

    fn prepare(conn: &mut Connection) -> Result<()> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        migrations().to_latest(conn)?;
        Ok(())
    }

    pub fn schema_version(&self) -> Result<i64> {
        Ok(self.conn.pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    pub fn tables(&self) -> Result<Vec<String>> {
        let mut st = self.conn.prepare(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
        )?;
        let names = st
            .query_map([], |r| r.get(0))?
            .collect::<std::result::Result<Vec<String>, _>>()?;
        Ok(names)
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| r.get(0))
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_secret(&self, name: &str) -> Result<Option<Vec<u8>>> {
        Ok(self
            .conn
            .query_row("SELECT ciphertext FROM secrets WHERE name = ?1", params![name], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn put_secret(&self, name: &str, ciphertext: &[u8]) -> Result<()> {
        self.conn.execute(
            "INSERT INTO secrets (name, ciphertext, updated_at) VALUES (?1, ?2, unixepoch())
             ON CONFLICT(name) DO UPDATE SET ciphertext = excluded.ciphertext, updated_at = excluded.updated_at",
            params![name, ciphertext],
        )?;
        Ok(())
    }

    pub fn delete_secret(&self, name: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM secrets WHERE name = ?1", params![name])?;
        Ok(())
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_to_the_latest_schema_with_every_planned_table() {
        let s = Store::memory().unwrap();
        assert_eq!(s.schema_version().unwrap(), 3);
        let t = s.tables().unwrap();
        for name in [
            "answers",
            "documents",
            "latency",
            "prepared_answers",
            "profiles",
            "secrets",
            "sessions",
            "settings",
            "turns",
        ] {
            assert!(t.iter().any(|x| x == name), "missing table {name}: {t:?}");
        }
    }

    #[test]
    fn reopening_a_file_keeps_data_and_does_not_re_migrate() {
        let dir = std::env::temp_dir().join(format!("bc-store-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.db");
        {
            let s = Store::open(&path).unwrap();
            s.set_setting("answer_length", "short").unwrap();
        }
        let s = Store::open(&path).unwrap();
        assert_eq!(s.get_setting("answer_length").unwrap().as_deref(), Some("short"));
        assert_eq!(s.schema_version().unwrap(), 3);
        drop(s);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_and_secrets_round_trip() {
        let s = Store::memory().unwrap();
        assert_eq!(s.get_setting("x").unwrap(), None);
        s.set_setting("x", "1").unwrap();
        s.set_setting("x", "2").unwrap();
        assert_eq!(s.get_setting("x").unwrap().as_deref(), Some("2"));
        s.put_secret("k", &[1, 2, 3]).unwrap();
        assert_eq!(s.get_secret("k").unwrap(), Some(vec![1, 2, 3]));
        s.delete_secret("k").unwrap();
        assert_eq!(s.get_secret("k").unwrap(), None);
    }

    #[test]
    fn migrations_are_valid() {
        migrations().validate().unwrap();
    }
}
