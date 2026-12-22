//! Écriture des tâches : création, modification champ par champ (historisée),
//! déplacement Kanban, corbeille et suppression définitive.

use rusqlite::{params, Connection, OptionalExtension, Transaction};

use super::history::{log, Event};
use super::search::reindex;
use super::{opt_str, Actor, Store};
use crate::error::{invalid, not_found};
use crate::model::*;
use crate::{time, Result};

pub(crate) const MAX_TITLE: usize = 500;

pub(crate) fn clean_title(t: &str) -> Result<String> {
    let t = t.trim().replace(['\r', '\n'], " ");
    if t.is_empty() {
        return Err(invalid("le titre est obligatoire"));
    }
    if t.chars().count() > MAX_TITLE {
        return Err(invalid(format!("titre trop long (max {MAX_TITLE} caractères)")));
    }
    Ok(t)
}

pub(crate) fn exists(conn: &Connection, table: &str, id: i64) -> Result<()> {
    let sql = format!("SELECT 1 FROM {table} WHERE id = ?1");
    conn.prepare_cached(&sql)?
        .query_row([id], |_| Ok(()))
        .optional()?
        .ok_or_else(|| not_found(format!("{table} {id}")))
}

pub(crate) fn default_status(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT id FROM statuses WHERE is_done = 0 AND is_archived = 0 ORDER BY position LIMIT 1",
        [],
        |r| r.get(0),
    )?)
}

fn status_name(conn: &Connection, id: i64) -> Result<(String, bool)> {
    conn.prepare_cached("SELECT name, is_done FROM statuses WHERE id = ?1")?
        .query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(|| not_found(format!("statut {id}")))
}

fn next_kanban_pos(conn: &Connection, status_id: i64) -> Result<f64> {
    Ok(conn.query_row(
        "SELECT coalesce(max(kanban_pos), 0) + 1 FROM tasks WHERE status_id = ?1 AND deleted_at IS NULL",
        [status_id],
        |r| r.get(0),
    )?)
}

fn check_parent(conn: &Connection, task_id: Option<i64>, parent: i64) -> Result<()> {
    exists(conn, "tasks", parent)?;
    let mut cur = Some(parent);
    let mut guard = 0;
    while let Some(id) = cur {
        if Some(id) == task_id {
            return Err(invalid("une tâche ne peut pas être sa propre sous-tâche"));
        }
        cur = conn.query_row("SELECT parent_id FROM tasks WHERE id = ?1", [id], |r| r.get(0))?;
        guard += 1;
        if guard > 64 {
            return Err(invalid("hiérarchie de sous-tâches trop profonde"));
        }
    }
    Ok(())
}

fn set_links(tx: &Transaction, table: &str, col: &str, task_id: i64, ids: &[i64]) -> Result<()> {
    tx.execute(&format!("DELETE FROM {table} WHERE task_id = ?1"), [task_id])?;
    let target = if col == "tag_id" { "tags" } else { "clients" };
    for id in ids {
        exists(tx, target, *id)?;
        tx.execute(
            &format!("INSERT OR IGNORE INTO {table} (task_id, {col}) VALUES (?1, ?2)"),
            params![task_id, id],
        )?;
    }
    Ok(())
}

fn link_names(conn: &Connection, sql: &str, task_id: i64) -> Result<String> {
    Ok(conn.query_row(sql, [task_id], |r| r.get::<_, Option<String>>(0))?.unwrap_or_default())
}

pub(crate) fn touch(conn: &Connection, task_id: i64) -> Result<()> {
    conn.prepare_cached("UPDATE tasks SET updated_at = ?1 WHERE id = ?2")?
        .execute(params![time::now(), task_id])?;
    Ok(())
}

pub(crate) fn insert_task(tx: &Transaction, actor: &Actor, t: &NewTask, uid: Option<&str>) -> Result<i64> {
    let title = clean_title(&t.title)?;
    let status_id = match t.status_id {
        Some(s) => {
            status_name(tx, s)?;
            s
        }
        None => default_status(tx)?,
    };
    if let Some(c) = t.category_id {
        exists(tx, "categories", c)?;
    }
    if let Some(p) = t.project_id {
        exists(tx, "projects", p)?;
    }
    if let Some(p) = t.parent_id {
        check_parent(tx, None, p)?;
    }
    let now = time::now();
    let uid = uid.map(str::to_string).unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let pos = next_kanban_pos(tx, status_id)?;
    tx.execute(
        "INSERT INTO tasks (uid, parent_id, title, description, notes, priority, status_id, category_id, project_id,
            start_date, due_date, start_time, end_time, kanban_pos, is_mine, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?16)",
        params![
            uid,
            t.parent_id,
            title,
            t.description,
            t.notes,
            t.priority.as_i64(),
            status_id,
            t.category_id,
            t.project_id,
            time::check_date(t.start_date.clone())?,
            time::check_date(t.due_date.clone())?,
            time::check_time(t.start_time.clone())?,
            time::check_time(t.end_time.clone())?,
            pos,
            t.is_mine.unwrap_or(true),
            now
        ],
    )?;
    let id = tx.last_insert_rowid();
    set_links(tx, "task_tags", "tag_id", id, &t.tag_ids)?;
    set_links(tx, "task_clients", "client_id", id, &t.client_ids)?;
    for (i, s) in t.steps.iter().filter(|s| !s.trim().is_empty()).enumerate() {
        tx.execute(
            "INSERT INTO steps (task_id, title, position, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
            params![id, clean_title(s)?, i as i64, now],
        )?;
    }
    log(tx, actor, Event::new(id, "create").with_value(title))?;
    reindex(tx, id)?;
    Ok(id)
}

impl Store {
    pub fn create_task(&mut self, t: &NewTask) -> Result<i64> {
        self.write(|tx, actor| insert_task(tx, actor, t, None))
    }

    pub fn create_task_with_uid(&mut self, t: &NewTask, uid: Option<&str>) -> Result<i64> {
        self.write(|tx, actor| insert_task(tx, actor, t, uid))
    }

    /// Création rapide depuis une seule ligne de saisie.
    pub fn quick_add(&mut self, title: &str) -> Result<i64> {
        self.create_task(&NewTask { title: title.to_string(), ..Default::default() })
    }

    pub fn update_task(&mut self, id: i64, p: &TaskPatch) -> Result<()> {
        self.write(|tx, actor| apply_patch(tx, actor, id, p))
    }

    pub fn set_status(&mut self, id: i64, status_id: i64) -> Result<()> {
        self.update_task(id, &TaskPatch { status_id: Some(status_id), ..Default::default() })
    }

    pub fn set_priority(&mut self, id: i64, priority: Priority) -> Result<()> {
        self.update_task(id, &TaskPatch { priority: Some(priority), ..Default::default() })
    }

    /// Glisser-déposer Kanban : place la tâche dans `status_id` à l'index `index`.
    pub fn move_task(&mut self, id: i64, status_id: i64, index: usize) -> Result<()> {
        self.write(|tx, actor| {
            exists(tx, "tasks", id)?;
            apply_patch(tx, actor, id, &TaskPatch { status_id: Some(status_id), ..Default::default() })?;
            let mut ids: Vec<i64> = tx
                .prepare("SELECT id FROM tasks WHERE status_id = ?1 AND deleted_at IS NULL AND id <> ?2 AND parent_id IS NULL ORDER BY kanban_pos, id")?
                .query_map(params![status_id, id], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            ids.insert(index.min(ids.len()), id);
            let mut st = tx.prepare("UPDATE tasks SET kanban_pos = ?1 WHERE id = ?2")?;
            for (i, tid) in ids.iter().enumerate() {
                st.execute(params![i as f64, tid])?;
            }
            Ok(())
        })
    }

    /// Mise à la corbeille (récupérable).
    pub fn delete_task(&mut self, id: i64) -> Result<()> {
        self.write(|tx, actor| {
            let title: String = tx
                .query_row("SELECT title FROM tasks WHERE id = ?1 AND deleted_at IS NULL", [id], |r| r.get(0))
                .optional()?
                .ok_or_else(|| not_found(format!("tâche {id}")))?;
            let now = time::now();
            tx.execute(
                "UPDATE tasks SET deleted_at = ?1, updated_at = ?1, timer_started_at = NULL WHERE id = ?2 OR parent_id = ?2",
                params![now, id],
            )?;
            log(tx, actor, Event::new(id, "trash").with_value(title))
        })
    }

    pub fn restore_task(&mut self, id: i64) -> Result<()> {
        self.write(|tx, actor| {
            let n = tx.execute(
                "UPDATE tasks SET deleted_at = NULL, updated_at = ?1 WHERE (id = ?2 OR parent_id = ?2) AND deleted_at IS NOT NULL",
                params![time::now(), id],
            )?;
            if n == 0 {
                return Err(not_found(format!("tâche {id} dans la corbeille")));
            }
            log(tx, actor, Event::new(id, "restore"))
        })
    }

    /// Suppression définitive (tâche déjà dans la corbeille) et de ses fichiers.
    pub fn purge_task(&mut self, id: i64) -> Result<()> {
        let files = self.write(|tx, _| {
            let in_trash: Option<Option<String>> = tx
                .query_row("SELECT deleted_at FROM tasks WHERE id = ?1", [id], |r| r.get(0))
                .optional()?;
            match in_trash {
                None => return Err(not_found(format!("tâche {id}"))),
                Some(None) => return Err(invalid("placez d'abord la tâche dans la corbeille")),
                Some(Some(_)) => {}
            }
            let files: Vec<String> = tx
                .prepare(
                    "WITH RECURSIVE sub(id) AS (SELECT ?1 UNION ALL SELECT t.id FROM tasks t JOIN sub ON t.parent_id = sub.id)
                     SELECT stored_name FROM attachments WHERE task_id IN (SELECT id FROM sub)",
                )?
                .query_map([id], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            tx.execute(
                "DELETE FROM search_index WHERE rowid IN (WITH RECURSIVE sub(id) AS (SELECT ?1 UNION ALL SELECT t.id FROM tasks t JOIN sub ON t.parent_id = sub.id) SELECT id FROM sub)",
                [id],
            )?;
            tx.execute("DELETE FROM tasks WHERE id = ?1", [id])?;
            Ok(files)
        })?;
        for f in files {
            let _ = std::fs::remove_file(self.paths().attachment(&f));
            let _ = std::fs::remove_file(self.paths().thumb(&f));
        }
        Ok(())
    }

    pub fn empty_trash(&mut self) -> Result<usize> {
        let ids: Vec<i64> = self
            .conn()
            .prepare("SELECT id FROM tasks WHERE deleted_at IS NOT NULL AND (parent_id IS NULL OR parent_id NOT IN (SELECT id FROM tasks WHERE deleted_at IS NOT NULL))")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for id in &ids {
            self.purge_task(*id)?;
        }
        Ok(ids.len())
    }
}

struct Current {
    title: String,
    description: String,
    notes: String,
    priority: i64,
    status_id: i64,
    category_id: Option<i64>,
    project_id: Option<i64>,
    parent_id: Option<i64>,
    start_date: Option<String>,
    due_date: Option<String>,
    start_time: Option<String>,
    end_time: Option<String>,
    is_mine: bool,
}

fn load_current(conn: &Connection, id: i64) -> Result<Current> {
    conn.prepare_cached(
        "SELECT title, description, notes, priority, status_id, category_id, project_id, parent_id,
            start_date, due_date, start_time, end_time, is_mine FROM tasks WHERE id = ?1 AND deleted_at IS NULL",
    )?
    .query_row([id], |r| {
        Ok(Current {
            title: r.get(0)?,
            description: r.get(1)?,
            notes: r.get(2)?,
            priority: r.get(3)?,
            status_id: r.get(4)?,
            category_id: r.get(5)?,
            project_id: r.get(6)?,
            parent_id: r.get(7)?,
            start_date: r.get(8)?,
            due_date: r.get(9)?,
            start_time: r.get(10)?,
            end_time: r.get(11)?,
            is_mine: r.get(12)?,
        })
    })
    .optional()?
    .ok_or_else(|| not_found(format!("tâche {id}")))
}

fn set_col<T: rusqlite::ToSql>(tx: &Transaction, id: i64, col: &str, v: T) -> Result<()> {
    tx.execute(&format!("UPDATE tasks SET {col} = ?1 WHERE id = ?2"), params![v, id])?;
    Ok(())
}

fn name_of(conn: &Connection, table: &str, id: Option<i64>) -> Option<String> {
    let id = id?;
    conn.query_row(&format!("SELECT name FROM {table} WHERE id = ?1"), [id], |r| r.get(0)).ok()
}

pub(crate) fn apply_patch(tx: &Transaction, actor: &Actor, id: i64, p: &TaskPatch) -> Result<()> {
    let cur = load_current(tx, id)?;
    let mut changed = false;
    macro_rules! text_field {
        ($field:ident, $col:literal, $value:expr) => {
            if let Some(v) = $value {
                if v != cur.$field {
                    set_col(tx, id, $col, &v)?;
                    log(tx, actor, Event::change(id, $col, Some(cur.$field.clone()), Some(v)))?;
                    changed = true;
                }
            }
        };
    }
    text_field!(title, "title", p.title.as_deref().map(clean_title).transpose()?);
    text_field!(description, "description", p.description.clone());
    text_field!(notes, "notes", p.notes.clone());

    macro_rules! opt_field {
        ($field:ident, $col:literal, $value:expr) => {
            if let Some(v) = $value {
                if v != cur.$field {
                    set_col(tx, id, $col, &v)?;
                    log(tx, actor, Event::change(id, $col, cur.$field.clone(), v))?;
                    changed = true;
                }
            }
        };
    }
    opt_field!(start_date, "start_date", p.start_date.clone().map(|v| time::check_date(v)).transpose()?);
    opt_field!(due_date, "due_date", p.due_date.clone().map(|v| time::check_date(v)).transpose()?);
    opt_field!(start_time, "start_time", p.start_time.clone().map(|v| time::check_time(v)).transpose()?);
    opt_field!(end_time, "end_time", p.end_time.clone().map(|v| time::check_time(v)).transpose()?);
    if changed {
        let (nd, ns): (Option<String>, Option<String>) =
            tx.query_row("SELECT due_date, start_time FROM tasks WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        if nd != cur.due_date || ns != cur.start_time {
            super::reminders::rearm_due_reminders(tx, id)?;
        }
    }

    if let Some(pr) = p.priority {
        if pr.as_i64() != cur.priority {
            set_col(tx, id, "priority", pr.as_i64())?;
            let old = Priority::from_i64(cur.priority).label().to_string();
            log(tx, actor, Event::change(id, "priority", Some(old), Some(pr.label().to_string())))?;
            changed = true;
        }
    }
    if let Some(s) = p.status_id {
        if s != cur.status_id {
            let (new_name, done) = status_name(tx, s)?;
            let (old_name, _) = status_name(tx, cur.status_id)?;
            set_col(tx, id, "status_id", s)?;
            set_col(tx, id, "kanban_pos", next_kanban_pos(tx, s)?)?;
            set_col(tx, id, "completed_at", if done { Some(time::now()) } else { None })?;
            log(tx, actor, Event::change(id, "status", Some(old_name), Some(new_name)))?;
            changed = true;
        }
    }
    if let Some(v) = p.category_id {
        if v != cur.category_id {
            if let Some(c) = v {
                exists(tx, "categories", c)?;
            }
            set_col(tx, id, "category_id", v)?;
            let ev = Event::change(id, "category", name_of(tx, "categories", cur.category_id), name_of(tx, "categories", v));
            log(tx, actor, ev)?;
            changed = true;
        }
    }
    if let Some(v) = p.project_id {
        if v != cur.project_id {
            if let Some(c) = v {
                exists(tx, "projects", c)?;
            }
            set_col(tx, id, "project_id", v)?;
            let ev = Event::change(id, "project", name_of(tx, "projects", cur.project_id), name_of(tx, "projects", v));
            log(tx, actor, ev)?;
            changed = true;
        }
    }
    if let Some(v) = p.parent_id {
        if v != cur.parent_id {
            if let Some(par) = v {
                check_parent(tx, Some(id), par)?;
            }
            set_col(tx, id, "parent_id", v)?;
            let ev = Event::change(id, "parent", cur.parent_id.map(|x| x.to_string()), v.map(|x| x.to_string()));
            log(tx, actor, ev)?;
            changed = true;
        }
    }
    if let Some(v) = p.is_mine {
        if v != cur.is_mine {
            set_col(tx, id, "is_mine", v)?;
            log(tx, actor, Event::change(id, "is_mine", Some(cur.is_mine.to_string()), Some(v.to_string())))?;
            changed = true;
        }
    }
    const TAGS: &str = "SELECT group_concat(g.name, ', ') FROM (SELECT g.name FROM task_tags tt JOIN tags g ON g.id = tt.tag_id WHERE tt.task_id = ?1 ORDER BY g.name) g";
    const CLIENTS: &str = "SELECT group_concat(c.name, ', ') FROM (SELECT c.name FROM task_clients tc JOIN clients c ON c.id = tc.client_id WHERE tc.task_id = ?1 ORDER BY c.name) c";
    for (ids, table, col, sql, field) in [
        (&p.tag_ids, "task_tags", "tag_id", TAGS, "tags"),
        (&p.client_ids, "task_clients", "client_id", CLIENTS, "clients"),
    ] {
        if let Some(ids) = ids {
            let before = link_names(tx, sql, id)?;
            set_links(tx, table, col, id, ids)?;
            let after = link_names(tx, sql, id)?;
            if before != after {
                log(tx, actor, Event::change(id, field, opt_str(Some(before)), opt_str(Some(after))))?;
                changed = true;
            }
        }
    }
    if changed {
        touch(tx, id)?;
        reindex(tx, id)?;
    }
    Ok(())
}
