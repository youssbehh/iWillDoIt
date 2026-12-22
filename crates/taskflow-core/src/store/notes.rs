use rusqlite::{params, OptionalExtension, Row};

use super::history::{log, Event};
use super::search::reindex;
use super::tasks::{exists, touch};
use super::Store;
use crate::error::{invalid, not_found};
use crate::model::Note;
use crate::{time, Result};

fn row(r: &Row) -> rusqlite::Result<Note> {
    Ok(Note {
        id: r.get(0)?,
        task_id: r.get(1)?,
        kind: r.get(2)?,
        content: r.get(3)?,
        created_at: r.get(4)?,
        updated_at: r.get(5)?,
    })
}

fn check_kind(kind: &str) -> Result<&'static str> {
    match kind {
        "note" | "" => Ok("note"),
        "comment" => Ok("comment"),
        o => Err(invalid(format!("type de note inconnu : {o}"))),
    }
}

impl Store {
    /// Notes et commentaires internes, dans l'ordre chronologique.
    pub fn list_notes(&self, task_id: i64) -> Result<Vec<Note>> {
        let mut st = self.conn().prepare_cached(
            "SELECT id, task_id, kind, content, created_at, updated_at FROM notes WHERE task_id = ?1 ORDER BY created_at, id",
        )?;
        let rows = st.query_map([task_id], row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get_note(&self, id: i64) -> Result<Note> {
        self.conn()
            .prepare_cached("SELECT id, task_id, kind, content, created_at, updated_at FROM notes WHERE id = ?1")?
            .query_row([id], row)
            .optional()?
            .ok_or_else(|| not_found(format!("note {id}")))
    }

    pub fn add_note(&mut self, task_id: i64, kind: &str, content: &str) -> Result<i64> {
        let kind = check_kind(kind)?;
        let content = content.trim().to_string();
        if content.is_empty() {
            return Err(invalid("la note est vide"));
        }
        self.write(|tx, actor| {
            exists(tx, "tasks", task_id)?;
            let now = time::now();
            tx.execute(
                "INSERT INTO notes (task_id, kind, content, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
                params![task_id, kind, content, now],
            )?;
            let id = tx.last_insert_rowid();
            log(tx, actor, Event::new(task_id, if kind == "comment" { "comment_add" } else { "note_add" }).with_value(content.clone()))?;
            touch(tx, task_id)?;
            reindex(tx, task_id)?;
            Ok(id)
        })
    }

    pub fn update_note(&mut self, id: i64, content: &str) -> Result<()> {
        let note = self.get_note(id)?;
        let content = content.trim().to_string();
        if content.is_empty() {
            return Err(invalid("la note est vide"));
        }
        if content == note.content {
            return Ok(());
        }
        self.write(|tx, actor| {
            tx.execute("UPDATE notes SET content = ?1, updated_at = ?2 WHERE id = ?3", params![content, time::now(), id])?;
            log(tx, actor, Event::change(note.task_id, "note", Some(note.content.clone()), Some(content.clone())))?;
            touch(tx, note.task_id)?;
            reindex(tx, note.task_id)
        })
    }

    pub fn delete_note(&mut self, id: i64) -> Result<()> {
        let note = self.get_note(id)?;
        self.write(|tx, actor| {
            tx.execute("DELETE FROM notes WHERE id = ?1", [id])?;
            log(tx, actor, Event::new(note.task_id, "note_delete").with_value(note.content.clone()))?;
            touch(tx, note.task_id)?;
            reindex(tx, note.task_id)
        })
    }
}
