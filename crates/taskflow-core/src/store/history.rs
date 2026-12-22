use rusqlite::{params, Connection, Row};

use super::{Actor, Store};
use crate::model::HistoryEntry;
use crate::{time, Result};

/// Une ligne d'historique, écrite dans la même transaction que la modification.
pub(crate) struct Event<'a> {
    pub task_id: Option<i64>,
    pub action: &'a str,
    pub field: Option<&'a str>,
    pub old: Option<String>,
    pub new: Option<String>,
}

impl<'a> Event<'a> {
    pub fn new(task_id: i64, action: &'a str) -> Self {
        Event { task_id: Some(task_id), action, field: None, old: None, new: None }
    }
    pub fn change(task_id: i64, field: &'a str, old: Option<String>, new: Option<String>) -> Self {
        Event { task_id: Some(task_id), action: "update", field: Some(field), old, new }
    }
    pub fn with_value(mut self, v: impl Into<String>) -> Self {
        self.new = Some(v.into());
        self
    }
}

const MAX_VALUE: usize = 500;

fn clip(v: Option<String>) -> Option<String> {
    v.map(|s| {
        if s.chars().count() > MAX_VALUE {
            let mut c: String = s.chars().take(MAX_VALUE).collect();
            c.push('…');
            c
        } else {
            s
        }
    })
}

pub(crate) fn log(conn: &Connection, actor: &Actor, e: Event) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO history (task_id, at, action, field, old_value, new_value, origin, tool, result)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'ok')",
    )?
    .execute(params![
        e.task_id,
        time::now(),
        e.action,
        e.field,
        clip(e.old),
        clip(e.new),
        actor.origin.as_str(),
        actor.tool
    ])?;
    Ok(())
}

fn row(r: &Row) -> rusqlite::Result<HistoryEntry> {
    Ok(HistoryEntry {
        id: r.get(0)?,
        task_id: r.get(1)?,
        task_title: r.get(2)?,
        at: r.get(3)?,
        action: r.get(4)?,
        field: r.get(5)?,
        old_value: r.get(6)?,
        new_value: r.get(7)?,
        origin: r.get(8)?,
        tool: r.get(9)?,
        result: r.get(10)?,
    })
}

const SELECT: &str = "SELECT h.id, h.task_id, t.title, h.at, h.action, h.field, h.old_value, h.new_value,
    h.origin, h.tool, h.result FROM history h LEFT JOIN tasks t ON t.id = h.task_id";

impl Store {
    pub fn task_history(&self, task_id: i64) -> Result<Vec<HistoryEntry>> {
        let mut st = self.conn().prepare_cached(&format!("{SELECT} WHERE h.task_id = ?1 ORDER BY h.id DESC"))?;
        let rows = st.query_map([task_id], row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Journal des actions effectuées par Claude Code (ou toute autre origine).
    pub fn history_by_origin(&self, origin: &str, limit: i64) -> Result<Vec<HistoryEntry>> {
        let mut st = self
            .conn()
            .prepare_cached(&format!("{SELECT} WHERE h.origin = ?1 ORDER BY h.id DESC LIMIT ?2"))?;
        let rows = st.query_map(params![origin, limit], row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Trace un appel MCP refusé ou en échec (aucune donnée sensible : outil + message).
    pub fn log_tool_failure(&mut self, task_id: Option<i64>, tool: &str, message: &str) -> Result<()> {
        self.log_tool_call(task_id, tool, "read", &format!("erreur : {message}"))
    }

    /// Trace un appel MCP (consultation ou échec) : outil, tâche, date, résultat, origine Claude.
    pub fn log_tool_call(&mut self, task_id: Option<i64>, tool: &str, action: &str, result: &str) -> Result<()> {
        let task_id = task_id.filter(|id| {
            self.conn()
                .query_row("SELECT 1 FROM tasks WHERE id = ?1", [id], |_| Ok(()))
                .is_ok()
        });
        let action = if result.starts_with("erreur") { "tool_error" } else { action };
        self.conn().execute(
            "INSERT INTO history (task_id, at, action, origin, tool, result) VALUES (?1, ?2, ?3, 'claude', ?4, ?5)",
            params![task_id, time::now(), action, tool, clip(Some(result.to_string()))],
        )?;
        Ok(())
    }
}
