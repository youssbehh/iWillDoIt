use rusqlite::{params, OptionalExtension, Row};

use super::search::reindex_where;
use super::Store;
use crate::error::{invalid, not_found};
use crate::model::{Client, ClientInput, TaskQuery, TaskSummary, View};
use crate::{time, Result};

const SELECT: &str = "SELECT c.id, c.name, c.company, c.email, c.phone, c.description, c.notes, c.created_at, c.updated_at,
    (SELECT count(*) FROM task_clients tc JOIN tasks t ON t.id = tc.task_id WHERE tc.client_id = c.id AND t.deleted_at IS NULL),
    (SELECT count(*) FROM task_clients tc JOIN tasks t ON t.id = tc.task_id JOIN statuses s ON s.id = t.status_id
        WHERE tc.client_id = c.id AND t.deleted_at IS NULL AND s.is_done = 0)
  FROM clients c";

fn row(r: &Row) -> rusqlite::Result<Client> {
    Ok(Client {
        id: r.get(0)?,
        name: r.get(1)?,
        company: r.get(2)?,
        email: r.get(3)?,
        phone: r.get(4)?,
        description: r.get(5)?,
        notes: r.get(6)?,
        created_at: r.get(7)?,
        updated_at: r.get(8)?,
        task_count: r.get(9)?,
        open_count: r.get(10)?,
    })
}

fn validate(c: &ClientInput) -> Result<ClientInput> {
    let name = c.name.trim().to_string();
    if name.is_empty() {
        return Err(invalid("le nom du client est obligatoire"));
    }
    let email = c.email.trim().to_string();
    if !email.is_empty() && (!email.contains('@') || email.contains(' ')) {
        return Err(invalid(format!("adresse e-mail invalide : {email}")));
    }
    Ok(ClientInput {
        name,
        company: c.company.trim().into(),
        email,
        phone: c.phone.trim().into(),
        description: c.description.clone(),
        notes: c.notes.clone(),
    })
}

/// Tâches d'un client regroupées pour sa fiche.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct ClientTasks {
    pub open: Vec<TaskSummary>,
    pub done: Vec<TaskSummary>,
    pub overdue: Vec<TaskSummary>,
    pub urgent: Vec<TaskSummary>,
}

impl Store {
    pub fn list_clients(&self, search: Option<&str>) -> Result<Vec<Client>> {
        let pattern = format!("%{}%", search.unwrap_or("").trim().replace('%', "\\%").replace('_', "\\_"));
        let mut st = self.conn().prepare_cached(&format!(
            "{SELECT} WHERE c.name LIKE ?1 ESCAPE '\\' OR c.company LIKE ?1 ESCAPE '\\' OR c.email LIKE ?1 ESCAPE '\\'
             ORDER BY c.name COLLATE NOCASE"
        ))?;
        let rows = st.query_map([pattern], row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get_client(&self, id: i64) -> Result<Client> {
        self.conn()
            .prepare_cached(&format!("{SELECT} WHERE c.id = ?1"))?
            .query_row([id], row)
            .optional()?
            .ok_or_else(|| not_found(format!("client {id}")))
    }

    pub fn create_client(&mut self, c: &ClientInput) -> Result<i64> {
        let c = validate(c)?;
        self.write(|tx, _| {
            let now = time::now();
            tx.execute(
                "INSERT INTO clients (name, company, email, phone, description, notes, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
                params![c.name, c.company, c.email, c.phone, c.description, c.notes, now],
            )?;
            Ok(tx.last_insert_rowid())
        })
    }

    pub fn update_client(&mut self, id: i64, c: &ClientInput) -> Result<()> {
        let c = validate(c)?;
        self.write(|tx, _| {
            let n = tx.execute(
                "UPDATE clients SET name = ?1, company = ?2, email = ?3, phone = ?4, description = ?5, notes = ?6, updated_at = ?7
                 WHERE id = ?8",
                params![c.name, c.company, c.email, c.phone, c.description, c.notes, time::now(), id],
            )?;
            if n == 0 {
                return Err(not_found(format!("client {id}")));
            }
            reindex_where(tx, "SELECT task_id FROM task_clients WHERE client_id = ?1", id)
        })
    }

    /// Supprime le client ; ses tâches sont conservées (seul le lien disparaît).
    pub fn delete_client(&mut self, id: i64) -> Result<()> {
        self.write(|tx, _| {
            let ids: Vec<i64> = tx
                .prepare("SELECT task_id FROM task_clients WHERE client_id = ?1")?
                .query_map([id], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            if tx.execute("DELETE FROM clients WHERE id = ?1", [id])? == 0 {
                return Err(not_found(format!("client {id}")));
            }
            for t in ids {
                super::search::reindex(tx, t)?;
            }
            Ok(())
        })
    }

    pub fn client_tasks(&self, id: i64) -> Result<ClientTasks> {
        self.get_client(id)?;
        let all = self.list_tasks(&TaskQuery {
            view: View::All,
            client_id: Some(id),
            include_done: true,
            include_subtasks: true,
            ..Default::default()
        })?;
        let mut out = ClientTasks::default();
        for t in all {
            if t.overdue {
                out.overdue.push(t.clone());
            }
            if t.priority.is_urgent() && !t.is_done {
                out.urgent.push(t.clone());
            }
            if t.is_done {
                out.done.push(t);
            } else {
                out.open.push(t);
            }
        }
        Ok(out)
    }
}
