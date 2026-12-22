//! Statuts, étiquettes et catégories personnalisables.

use rusqlite::{params, OptionalExtension};

use super::search::reindex_where;
use super::{check_color, Store};
use crate::error::{invalid, not_found};
use crate::model::{Label, Status};
use crate::Result;

#[derive(Clone, Copy)]
pub enum LabelKind {
    Tag,
    Category,
}

impl LabelKind {
    fn table(self) -> &'static str {
        match self {
            LabelKind::Tag => "tags",
            LabelKind::Category => "categories",
        }
    }
    fn reindex_sql(self) -> &'static str {
        match self {
            LabelKind::Tag => "SELECT task_id FROM task_tags WHERE tag_id = ?1",
            LabelKind::Category => "SELECT id FROM tasks WHERE category_id = ?1",
        }
    }
}

fn clean_name(n: &str) -> Result<String> {
    let n = n.trim().to_string();
    if n.is_empty() {
        return Err(invalid("le nom est obligatoire"));
    }
    Ok(n)
}

impl Store {
    pub fn list_statuses(&self) -> Result<Vec<Status>> {
        let mut st = self
            .conn()
            .prepare_cached("SELECT id, name, color, position, is_done, is_archived FROM statuses ORDER BY position, id")?;
        let rows = st.query_map([], |r| {
            Ok(Status {
                id: r.get(0)?,
                name: r.get(1)?,
                color: r.get(2)?,
                position: r.get(3)?,
                is_done: r.get(4)?,
                is_archived: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn status_by_name(&self, name: &str) -> Result<Status> {
        let n = name.trim().to_lowercase();
        self.list_statuses()?
            .into_iter()
            .find(|s| s.name.to_lowercase() == n || s.id.to_string() == n)
            .ok_or_else(|| not_found(format!("statut « {name} »")))
    }

    pub fn create_status(&mut self, name: &str, color: &str, is_done: bool) -> Result<i64> {
        let name = clean_name(name)?;
        let color = check_color(color, "#8a8f98");
        self.write(|tx, _| {
            let pos: i64 = tx.query_row("SELECT coalesce(max(position), -1) + 1 FROM statuses", [], |r| r.get(0))?;
            tx.execute(
                "INSERT INTO statuses (name, color, position, is_done) VALUES (?1, ?2, ?3, ?4)",
                params![name, color, pos, is_done],
            )?;
            Ok(tx.last_insert_rowid())
        })
    }

    pub fn update_status(&mut self, id: i64, name: &str, color: &str, is_done: bool) -> Result<()> {
        let name = clean_name(name)?;
        let color = check_color(color, "#8a8f98");
        self.write(|tx, _| {
            if tx.execute("UPDATE statuses SET name = ?1, color = ?2, is_done = ?3 WHERE id = ?4", params![name, color, is_done, id])? == 0 {
                return Err(not_found(format!("statut {id}")));
            }
            Ok(())
        })
    }

    pub fn reorder_statuses(&mut self, ordered: &[i64]) -> Result<()> {
        self.write(|tx, _| {
            for (i, id) in ordered.iter().enumerate() {
                tx.execute("UPDATE statuses SET position = ?1 WHERE id = ?2", params![i as i64, id])?;
            }
            Ok(())
        })
    }

    /// Supprime un statut inutilisé (les tâches doivent d'abord être déplacées).
    pub fn delete_status(&mut self, id: i64) -> Result<()> {
        self.write(|tx, _| {
            let used: i64 = tx.query_row("SELECT count(*) FROM tasks WHERE status_id = ?1", [id], |r| r.get(0))?;
            if used > 0 {
                return Err(invalid(format!("{used} tâche(s) utilisent encore ce statut")));
            }
            let archived: Option<bool> =
                tx.query_row("SELECT is_archived FROM statuses WHERE id = ?1", [id], |r| r.get(0)).optional()?;
            match archived {
                None => Err(not_found(format!("statut {id}"))),
                Some(true) => Err(invalid("le statut d'archivage ne peut pas être supprimé")),
                Some(false) => {
                    tx.execute("DELETE FROM statuses WHERE id = ?1", [id])?;
                    Ok(())
                }
            }
        })
    }

    pub fn archive_status(&self) -> Result<i64> {
        Ok(self.conn().query_row("SELECT id FROM statuses WHERE is_archived = 1 ORDER BY position LIMIT 1", [], |r| r.get(0))?)
    }

    pub fn done_status(&self) -> Result<i64> {
        Ok(self.conn().query_row(
            "SELECT id FROM statuses WHERE is_done = 1 AND is_archived = 0 ORDER BY position LIMIT 1",
            [],
            |r| r.get(0),
        )?)
    }

    pub fn list_labels(&self, kind: LabelKind) -> Result<Vec<Label>> {
        let mut st = self
            .conn()
            .prepare_cached(&format!("SELECT id, name, color FROM {} ORDER BY name COLLATE NOCASE", kind.table()))?;
        let rows = st.query_map([], |r| Ok(Label { id: r.get(0)?, name: r.get(1)?, color: r.get(2)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn create_label(&mut self, kind: LabelKind, name: &str, color: &str) -> Result<i64> {
        let name = clean_name(name)?;
        let color = check_color(color, "#0ea5e9");
        self.write(|tx, _| {
            tx.execute(&format!("INSERT INTO {} (name, color) VALUES (?1, ?2)", kind.table()), params![name, color])
                .map_err(|e| match e {
                    rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation => {
                        invalid(format!("« {name} » existe déjà"))
                    }
                    e => e.into(),
                })?;
            Ok(tx.last_insert_rowid())
        })
    }

    /// Retrouve une étiquette par son nom ou la crée.
    pub fn ensure_label(&mut self, kind: LabelKind, name: &str) -> Result<i64> {
        let n = clean_name(name)?;
        let found: Option<i64> = self
            .conn()
            .query_row(&format!("SELECT id FROM {} WHERE name = ?1 COLLATE NOCASE", kind.table()), [&n], |r| r.get(0))
            .optional()?;
        match found {
            Some(id) => Ok(id),
            None => self.create_label(kind, &n, ""),
        }
    }

    pub fn update_label(&mut self, kind: LabelKind, id: i64, name: &str, color: &str) -> Result<()> {
        let name = clean_name(name)?;
        let color = check_color(color, "#0ea5e9");
        self.write(|tx, _| {
            if tx.execute(&format!("UPDATE {} SET name = ?1, color = ?2 WHERE id = ?3", kind.table()), params![name, color, id])? == 0 {
                return Err(not_found(format!("étiquette {id}")));
            }
            reindex_where(tx, kind.reindex_sql(), id)
        })
    }

    pub fn delete_label(&mut self, kind: LabelKind, id: i64) -> Result<()> {
        self.write(|tx, _| {
            let ids: Vec<i64> = tx
                .prepare(kind.reindex_sql())?
                .query_map([id], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            if tx.execute(&format!("DELETE FROM {} WHERE id = ?1", kind.table()), [id])? == 0 {
                return Err(not_found(format!("étiquette {id}")));
            }
            for t in ids {
                super::search::reindex(tx, t)?;
            }
            Ok(())
        })
    }
}
