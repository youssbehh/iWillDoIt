use rusqlite::{params, OptionalExtension, Row};

use super::search::reindex_where;
use super::{check_color, Store};
use crate::error::{invalid, not_found};
use crate::model::{Project, ProjectInput};
use crate::{time, Result};

const SELECT: &str = "SELECT p.id, p.name, p.description, p.color, p.status, p.created_at, p.updated_at,
    (SELECT count(*) FROM tasks t WHERE t.project_id = p.id AND t.deleted_at IS NULL),
    (SELECT count(*) FROM tasks t JOIN statuses s ON s.id = t.status_id WHERE t.project_id = p.id AND t.deleted_at IS NULL AND s.is_done = 0)
  FROM projects p";

pub const PROJECT_STATUSES: [(&str, &str); 4] =
    [("active", "Actif"), ("paused", "En pause"), ("done", "Terminé"), ("archived", "Archivé")];

fn row(r: &Row) -> rusqlite::Result<Project> {
    Ok(Project {
        id: r.get(0)?,
        name: r.get(1)?,
        description: r.get(2)?,
        color: r.get(3)?,
        status: r.get(4)?,
        created_at: r.get(5)?,
        updated_at: r.get(6)?,
        task_count: r.get(7)?,
        open_count: r.get(8)?,
    })
}

fn validate(p: &ProjectInput) -> Result<ProjectInput> {
    let name = p.name.trim().to_string();
    if name.is_empty() {
        return Err(invalid("le nom du projet est obligatoire"));
    }
    let status = if p.status.is_empty() { "active".to_string() } else { p.status.clone() };
    if !PROJECT_STATUSES.iter().any(|(k, _)| *k == status) {
        return Err(invalid(format!("statut de projet inconnu : {status}")));
    }
    Ok(ProjectInput { name, description: p.description.clone(), color: check_color(&p.color, "#6366f1"), status })
}

impl Store {
    pub fn list_projects(&self, include_archived: bool) -> Result<Vec<Project>> {
        let filter = if include_archived { "" } else { "WHERE p.status <> 'archived'" };
        let mut st = self.conn().prepare_cached(&format!("{SELECT} {filter} ORDER BY p.name COLLATE NOCASE"))?;
        let rows = st.query_map([], row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get_project(&self, id: i64) -> Result<Project> {
        self.conn()
            .prepare_cached(&format!("{SELECT} WHERE p.id = ?1"))?
            .query_row([id], row)
            .optional()?
            .ok_or_else(|| not_found(format!("projet {id}")))
    }

    pub fn create_project(&mut self, p: &ProjectInput) -> Result<i64> {
        let p = validate(p)?;
        self.write(|tx, _| {
            let now = time::now();
            tx.execute(
                "INSERT INTO projects (name, description, color, status, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                params![p.name, p.description, p.color, p.status, now],
            )?;
            Ok(tx.last_insert_rowid())
        })
    }

    pub fn update_project(&mut self, id: i64, p: &ProjectInput) -> Result<()> {
        let p = validate(p)?;
        self.write(|tx, _| {
            let n = tx.execute(
                "UPDATE projects SET name = ?1, description = ?2, color = ?3, status = ?4, updated_at = ?5 WHERE id = ?6",
                params![p.name, p.description, p.color, p.status, time::now(), id],
            )?;
            if n == 0 {
                return Err(not_found(format!("projet {id}")));
            }
            reindex_where(tx, "SELECT id FROM tasks WHERE project_id = ?1", id)
        })
    }

    /// Supprime le projet ; les tâches restent, sans projet.
    pub fn delete_project(&mut self, id: i64) -> Result<()> {
        self.write(|tx, _| {
            let ids: Vec<i64> = tx
                .prepare("SELECT id FROM tasks WHERE project_id = ?1")?
                .query_map([id], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            if tx.execute("DELETE FROM projects WHERE id = ?1", [id])? == 0 {
                return Err(not_found(format!("projet {id}")));
            }
            for t in ids {
                super::search::reindex(tx, t)?;
            }
            Ok(())
        })
    }
}
