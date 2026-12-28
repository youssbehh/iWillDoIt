//! Lecture des tâches : listes filtrées/triées, fiche complète.

use rusqlite::types::ToSql;
use rusqlite::{params_from_iter, OptionalExtension, Row};

use super::search::fts_query;
use super::Store;
use crate::error::not_found;
use crate::model::*;
use crate::{time, Result};

const SUMMARY_SELECT: &str = "SELECT t.id, t.uid, t.parent_id, t.title, t.priority, t.status_id, s.name, s.color, s.is_done,
    t.due_date, t.start_time, t.end_time, t.project_id, p.name, p.color,
    (SELECT group_concat(c.name, char(31)) FROM task_clients tc JOIN clients c ON c.id = tc.client_id WHERE tc.task_id = t.id),
    (SELECT group_concat(g.name, char(31)) FROM task_tags tt JOIN tags g ON g.id = tt.tag_id WHERE tt.task_id = t.id),
    (SELECT count(*) FROM steps st WHERE st.task_id = t.id AND st.done = 1),
    (SELECT count(*) FROM steps st WHERE st.task_id = t.id),
    (SELECT count(*) FROM attachments a WHERE a.task_id = t.id),
    t.kanban_pos, t.timer_started_at IS NOT NULL, t.time_spent_secs, t.created_at, t.updated_at, t.deleted_at,
    (SELECT count(*) FROM tasks c JOIN statuses cs ON cs.id = c.status_id WHERE c.parent_id = t.id AND c.deleted_at IS NULL AND cs.is_done = 1),
    (SELECT count(*) FROM tasks c WHERE c.parent_id = t.id AND c.deleted_at IS NULL)
  FROM tasks t
  JOIN statuses s ON s.id = t.status_id
  LEFT JOIN projects p ON p.id = t.project_id";

fn split(v: Option<String>) -> Vec<String> {
    v.map(|s| s.split('\u{1f}').map(str::to_string).collect()).unwrap_or_default()
}

pub(crate) fn summary_row(r: &Row, today: &str) -> rusqlite::Result<TaskSummary> {
    let is_done: bool = r.get(8)?;
    let due: Option<String> = r.get(9)?;
    let overdue = !is_done && due.as_deref().is_some_and(|d| d < today);
    Ok(TaskSummary {
        id: r.get(0)?,
        uid: r.get(1)?,
        parent_id: r.get(2)?,
        title: r.get(3)?,
        priority: Priority::from_i64(r.get(4)?),
        status_id: r.get(5)?,
        status: r.get(6)?,
        status_color: r.get(7)?,
        is_done,
        due_date: due,
        start_time: r.get(10)?,
        end_time: r.get(11)?,
        project_id: r.get(12)?,
        project: r.get(13)?,
        project_color: r.get(14)?,
        clients: split(r.get(15)?),
        tags: split(r.get(16)?),
        steps_done: r.get(17)?,
        steps_total: r.get(18)?,
        attachment_count: r.get(19)?,
        kanban_pos: r.get(20)?,
        overdue,
        timer_running: r.get(21)?,
        time_spent_secs: r.get(22)?,
        created_at: r.get(23)?,
        updated_at: r.get(24)?,
        deleted_at: r.get(25)?,
        subtasks_done: r.get(26)?,
        subtasks_total: r.get(27)?,
    })
}

fn build_where(q: &TaskQuery, today: &str) -> (String, Vec<Box<dyn ToSql>>) {
    let mut w: Vec<String> = Vec::new();
    let mut p: Vec<Box<dyn ToSql>> = Vec::new();
    if q.view == View::Trash {
        w.push("t.deleted_at IS NOT NULL".into());
    } else {
        w.push("t.deleted_at IS NULL".into());
        if q.view == View::Archived {
            w.push("s.is_archived = 1".into());
        } else {
            w.push("s.is_archived = 0".into());
            let hide_done = !q.include_done || matches!(q.view, View::Today | View::Upcoming | View::Urgent);
            if hide_done {
                w.push("s.is_done = 0".into());
            }
        }
    }
    match q.view {
        View::Today => {
            w.push("((t.due_date IS NOT NULL AND t.due_date <= ?) OR t.start_date = ?)".into());
            p.push(Box::new(today.to_string()));
            p.push(Box::new(today.to_string()));
        }
        View::Upcoming => {
            w.push("t.due_date > ?".into());
            p.push(Box::new(today.to_string()));
        }
        View::Urgent => w.push(format!("t.priority >= {}", Priority::Urgent.as_i64())),
        View::Mine => w.push("t.is_mine = 1".into()),
        _ => {}
    }
    if !q.include_subtasks && q.view != View::Trash {
        w.push("t.parent_id IS NULL".into());
    }
    if let Some(fts) = q.search.as_deref().and_then(fts_query) {
        w.push("t.id IN (SELECT rowid FROM search_index WHERE search_index MATCH ?)".into());
        p.push(Box::new(fts));
    }
    if let Some(id) = q.project_id {
        w.push("t.project_id = ?".into());
        p.push(Box::new(id));
    }
    if let Some(id) = q.client_id {
        w.push("EXISTS (SELECT 1 FROM task_clients x WHERE x.task_id = t.id AND x.client_id = ?)".into());
        p.push(Box::new(id));
    }
    if let Some(id) = q.status_id {
        w.push("t.status_id = ?".into());
        p.push(Box::new(id));
    }
    if let Some(id) = q.category_id {
        w.push("t.category_id = ?".into());
        p.push(Box::new(id));
    }
    for tag in &q.tag_ids {
        w.push("EXISTS (SELECT 1 FROM task_tags x WHERE x.task_id = t.id AND x.tag_id = ?)".into());
        p.push(Box::new(*tag));
    }
    if let Some(min) = q.min_priority {
        w.push(format!("t.priority >= {}", min.as_i64()));
    }
    if q.overdue_only {
        w.push("s.is_done = 0 AND t.due_date < ?".into());
        p.push(Box::new(today.to_string()));
    }
    (w.join(" AND "), p)
}

fn order_by(q: &TaskQuery) -> String {
    let dir = if q.descending { "DESC" } else { "ASC" };
    let inv = if q.descending { "ASC" } else { "DESC" };
    match q.sort {
        Sort::Smart => "s.is_done ASC, t.priority DESC, t.due_date IS NULL, t.due_date ASC, t.updated_at DESC".into(),
        Sort::Created => format!("t.created_at {dir}, t.id {dir}"),
        Sort::Due => format!("t.due_date IS NULL, t.due_date {dir}, t.start_time {dir}, t.priority DESC"),
        Sort::Priority => format!("t.priority {inv}, t.due_date IS NULL, t.due_date ASC"),
        Sort::Status => format!("s.position {dir}, t.priority DESC"),
        Sort::Updated => format!("t.updated_at {dir}, t.id {dir}"),
        Sort::Title => format!("t.title COLLATE NOCASE {dir}"),
        Sort::Kanban => "s.position ASC, t.kanban_pos ASC, t.id ASC".into(),
    }
}

impl Store {
    pub fn list_tasks(&self, q: &TaskQuery) -> Result<Vec<TaskSummary>> {
        let today = time::today_str();
        let (where_sql, mut params) = build_where(q, &today);
        let mut sql = format!("{SUMMARY_SELECT} WHERE {where_sql} ORDER BY {}", order_by(q));
        if let Some(limit) = q.limit {
            sql.push_str(" LIMIT ? OFFSET ?");
            params.push(Box::new(limit));
            params.push(Box::new(q.offset));
        }
        let mut st = self.conn().prepare_cached(&sql)?;
        let rows = st.query_map(params_from_iter(params.iter()), |r| summary_row(r, &today))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn count_tasks(&self, q: &TaskQuery) -> Result<i64> {
        let today = time::today_str();
        let (where_sql, params) = build_where(q, &today);
        let sql = format!("SELECT count(*) FROM tasks t JOIN statuses s ON s.id = t.status_id WHERE {where_sql}");
        Ok(self.conn().prepare_cached(&sql)?.query_row(params_from_iter(params.iter()), |r| r.get(0))?)
    }

    pub fn task_summary(&self, id: i64) -> Result<TaskSummary> {
        let today = time::today_str();
        self.conn()
            .prepare_cached(&format!("{SUMMARY_SELECT} WHERE t.id = ?1"))?
            .query_row([id], |r| summary_row(r, &today))
            .optional()?
            .ok_or_else(|| not_found(format!("tâche {id}")))
    }

    pub fn get_task(&self, id: i64) -> Result<Task> {
        let mut task = self
            .conn()
            .prepare_cached(
                "SELECT t.id, t.uid, t.parent_id, t.title, t.description, t.notes, t.priority,
                    t.status_id, s.name, s.color, s.position, s.is_done, s.is_archived,
                    t.category_id, c.name, c.color, t.project_id, p.name,
                    t.start_date, t.due_date, t.start_time, t.end_time, t.time_spent_secs, t.timer_started_at,
                    t.is_mine, t.created_at, t.updated_at, t.completed_at, t.deleted_at
                 FROM tasks t JOIN statuses s ON s.id = t.status_id
                 LEFT JOIN categories c ON c.id = t.category_id
                 LEFT JOIN projects p ON p.id = t.project_id WHERE t.id = ?1",
            )?
            .query_row([id], |r| {
                let category = match r.get::<_, Option<i64>>(13)? {
                    Some(cid) => Some(Label { id: cid, name: r.get(14)?, color: r.get(15)? }),
                    None => None,
                };
                Ok(Task {
                    id: r.get(0)?,
                    uid: r.get(1)?,
                    parent_id: r.get(2)?,
                    title: r.get(3)?,
                    description: r.get(4)?,
                    notes: r.get(5)?,
                    priority: Priority::from_i64(r.get(6)?),
                    status: Some(Status {
                        id: r.get(7)?,
                        name: r.get(8)?,
                        color: r.get(9)?,
                        position: r.get(10)?,
                        is_done: r.get(11)?,
                        is_archived: r.get(12)?,
                    }),
                    category,
                    project_id: r.get(16)?,
                    project: r.get(17)?,
                    start_date: r.get(18)?,
                    due_date: r.get(19)?,
                    start_time: r.get(20)?,
                    end_time: r.get(21)?,
                    time_spent_secs: r.get(22)?,
                    timer_started_at: r.get(23)?,
                    is_mine: r.get(24)?,
                    created_at: r.get(25)?,
                    updated_at: r.get(26)?,
                    completed_at: r.get(27)?,
                    deleted_at: r.get(28)?,
                    tags: Vec::new(),
                    clients: Vec::new(),
                })
            })
            .optional()?
            .ok_or_else(|| not_found(format!("tâche {id}")))?;
        task.tags = self.labels_of(
            "SELECT g.id, g.name, g.color FROM task_tags tt JOIN tags g ON g.id = tt.tag_id WHERE tt.task_id = ?1 ORDER BY g.name",
            id,
        )?;
        task.clients = self.labels_of(
            "SELECT c.id, c.name, '' FROM task_clients tc JOIN clients c ON c.id = tc.client_id WHERE tc.task_id = ?1 ORDER BY c.name",
            id,
        )?;
        Ok(task)
    }

    fn labels_of(&self, sql: &str, id: i64) -> Result<Vec<Label>> {
        let mut st = self.conn().prepare_cached(sql)?;
        let rows = st.query_map([id], |r| Ok(Label { id: r.get(0)?, name: r.get(1)?, color: r.get(2)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn task_detail(&self, id: i64) -> Result<TaskDetail> {
        let task = self.get_task(id)?;
        let steps = self.list_steps(id)?;
        let steps_done = steps.iter().filter(|s| s.done).count() as i64;
        let subtasks = self.subtasks(id)?;
        Ok(TaskDetail {
            steps_total: steps.len() as i64,
            steps_done,
            steps,
            notes: self.list_notes(id)?,
            attachments: self.list_attachments(id)?,
            reminders: self.list_reminders(id)?,
            subtasks,
            task,
        })
    }

    pub fn subtasks(&self, parent_id: i64) -> Result<Vec<TaskSummary>> {
        let today = time::today_str();
        let mut st = self.conn().prepare_cached(&format!(
            "{SUMMARY_SELECT} WHERE t.parent_id = ?1 AND t.deleted_at IS NULL ORDER BY t.kanban_pos, t.id"
        ))?;
        let rows = st.query_map([parent_id], |r| summary_row(r, &today))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn task_id_by_uid(&self, uid: &str) -> Result<Option<i64>> {
        Ok(self
            .conn()
            .query_row("SELECT id FROM tasks WHERE uid = ?1", [uid], |r| r.get(0))
            .optional()?)
    }
}
