use rusqlite::{params, OptionalExtension};

use super::Store;
use crate::error::{invalid, not_found};
use crate::model::{NewTask, Template};
use crate::{time, Result};

impl Store {
    pub fn list_templates(&self) -> Result<Vec<Template>> {
        let mut st = self
            .conn()
            .prepare_cached("SELECT id, name, payload, created_at FROM templates ORDER BY name COLLATE NOCASE")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?, r.get(3)?)))?;
        let mut out = Vec::new();
        for row in rows {
            let (id, name, payload, created_at) = row?;
            out.push(Template { id, name, payload: serde_json::from_str(&payload)?, created_at });
        }
        Ok(out)
    }

    pub fn get_template(&self, id: i64) -> Result<Template> {
        self.list_templates()?
            .into_iter()
            .find(|t| t.id == id)
            .ok_or_else(|| not_found(format!("modèle {id}")))
    }

    pub fn save_template(&mut self, name: &str, payload: &NewTask) -> Result<i64> {
        let name = name.trim();
        if name.is_empty() {
            return Err(invalid("le nom du modèle est obligatoire"));
        }
        let json = serde_json::to_string(payload)?;
        let existing: Option<i64> =
            self.conn().query_row("SELECT id FROM templates WHERE name = ?1", [name], |r| r.get(0)).optional()?;
        if let Some(id) = existing {
            self.conn().execute("UPDATE templates SET payload = ?1 WHERE id = ?2", params![json, id])?;
            return Ok(id);
        }
        self.conn().execute(
            "INSERT INTO templates (name, payload, created_at) VALUES (?1, ?2, ?3)",
            params![name, json, time::now()],
        )?;
        Ok(self.conn().last_insert_rowid())
    }

    /// Crée un modèle à partir d'une tâche existante (titre, description, étapes, classement).
    pub fn template_from_task(&mut self, task_id: i64, name: &str) -> Result<i64> {
        let t = self.get_task(task_id)?;
        let steps = self.list_steps(task_id)?.into_iter().map(|s| s.title).collect();
        let payload = NewTask {
            title: t.title,
            description: t.description,
            notes: t.notes,
            priority: t.priority,
            category_id: t.category.map(|c| c.id),
            project_id: t.project_id,
            tag_ids: t.tags.iter().map(|l| l.id).collect(),
            client_ids: t.clients.iter().map(|l| l.id).collect(),
            steps,
            ..Default::default()
        };
        self.save_template(name, &payload)
    }

    pub fn delete_template(&mut self, id: i64) -> Result<()> {
        if self.conn().execute("DELETE FROM templates WHERE id = ?1", [id])? == 0 {
            return Err(not_found(format!("modèle {id}")));
        }
        Ok(())
    }

    pub fn create_from_template(&mut self, id: i64, title: Option<&str>) -> Result<i64> {
        let mut payload = self.get_template(id)?.payload;
        if let Some(t) = title.filter(|t| !t.trim().is_empty()) {
            payload.title = t.to_string();
        }
        payload.tag_ids.retain(|tid| self.conn().query_row("SELECT 1 FROM tags WHERE id = ?1", [tid], |_| Ok(())).is_ok());
        payload.client_ids.retain(|cid| self.conn().query_row("SELECT 1 FROM clients WHERE id = ?1", [cid], |_| Ok(())).is_ok());
        if let Some(p) = payload.project_id {
            if self.conn().query_row("SELECT 1 FROM projects WHERE id = ?1", [p], |_| Ok(())).is_err() {
                payload.project_id = None;
            }
        }
        if let Some(c) = payload.category_id {
            if self.conn().query_row("SELECT 1 FROM categories WHERE id = ?1", [c], |_| Ok(())).is_err() {
                payload.category_id = None;
            }
        }
        payload.status_id = None;
        self.create_task(&payload)
    }
}
