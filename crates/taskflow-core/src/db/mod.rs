//! Ouverture de SQLite et migrations versionnées (`PRAGMA user_version`).

use std::path::Path;
use std::time::Duration;

use rusqlite::Connection;

use crate::error::{Error, Result};

const MIGRATIONS: &[&str] = &[include_str!("sql/001_init.sql"), include_str!("sql/002_board_items.sql")];

pub fn schema_version() -> i64 {
    MIGRATIONS.len() as i64
}

/// Ouvre (ou crée) la base : WAL, clés étrangères, synchronisation complète
/// pour ne rien perdre lors d'une coupure, puis migrations.
pub fn open(path: &Path) -> Result<Connection> {
    let mut conn = Connection::open(path)?;
    configure(&conn)?;
    migrate(&mut conn)?;
    Ok(conn)
}

pub fn configure(conn: &Connection) -> Result<()> {
    conn.busy_timeout(Duration::from_secs(10))?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "FULL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.pragma_update(None, "temp_store", "MEMORY")?;
    conn.pragma_update(None, "cache_size", -2000)?;
    conn.set_prepared_statement_cache_capacity(64);
    Ok(())
}

pub fn migrate(conn: &mut Connection) -> Result<()> {
    let current: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if current > schema_version() {
        return Err(Error::Invalid(format!(
            "la base a été créée par une version plus récente (schéma {current})"
        )));
    }
    for (i, sql) in MIGRATIONS.iter().enumerate() {
        let version = i as i64 + 1;
        if version <= current {
            continue;
        }
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
    }
    Ok(())
}

/// `PRAGMA integrity_check` + contrôle des clés étrangères.
pub fn integrity_check(conn: &Connection) -> Result<Vec<String>> {
    let mut problems = Vec::new();
    let mut st = conn.prepare("PRAGMA integrity_check")?;
    let rows = st.query_map([], |r| r.get::<_, String>(0))?;
    for r in rows {
        let r = r?;
        if r != "ok" {
            problems.push(r);
        }
    }
    let mut fk = conn.prepare("PRAGMA foreign_key_check")?;
    let n = fk.query_map([], |r| r.get::<_, String>(0))?.count();
    if n > 0 {
        problems.push(format!("{n} référence(s) cassée(s)"));
    }
    Ok(problems)
}
