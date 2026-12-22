//! Chronomètre : un seul chronomètre actif à la fois.

use rusqlite::{params, Connection, OptionalExtension};

use super::history::{log, Event};
use super::tasks::exists;
use super::{Actor, Store};
use crate::error::invalid;
use crate::{time, Result};

fn stop(conn: &Connection, actor: &Actor, task_id: i64) -> Result<i64> {
    let started: Option<String> = conn
        .query_row("SELECT timer_started_at FROM tasks WHERE id = ?1", [task_id], |r| r.get(0))
        .optional()?
        .flatten();
    let Some(started) = started else { return Ok(0) };
    let now = time::now();
    let secs = match (time::parse_ts(&started), time::parse_ts(&now)) {
        (Some(a), Some(b)) => (b - a).num_seconds().max(0),
        _ => 0,
    };
    conn.execute(
        "UPDATE tasks SET timer_started_at = NULL, time_spent_secs = time_spent_secs + ?1, updated_at = ?2 WHERE id = ?3",
        params![secs, now, task_id],
    )?;
    conn.execute(
        "INSERT INTO time_entries (task_id, started_at, ended_at, seconds) VALUES (?1, ?2, ?3, ?4)",
        params![task_id, started, now, secs],
    )?;
    log(conn, actor, Event::new(task_id, "timer_stop").with_value(time::format_duration(secs)))?;
    Ok(secs)
}

impl Store {
    pub fn start_timer(&mut self, task_id: i64) -> Result<()> {
        self.write(|tx, actor| {
            exists(tx, "tasks", task_id)?;
            let running: Vec<i64> = tx
                .prepare("SELECT id FROM tasks WHERE timer_started_at IS NOT NULL")?
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            if running.contains(&task_id) {
                return Ok(());
            }
            for id in running {
                stop(tx, actor, id)?;
            }
            tx.execute("UPDATE tasks SET timer_started_at = ?1 WHERE id = ?2", params![time::now(), task_id])?;
            log(tx, actor, Event::new(task_id, "timer_start"))
        })
    }

    /// Arrête le chronomètre ; retourne la durée ajoutée (secondes).
    pub fn stop_timer(&mut self, task_id: i64) -> Result<i64> {
        self.write(|tx, actor| stop(tx, actor, task_id))
    }

    pub fn running_timer(&self) -> Result<Option<(i64, String)>> {
        Ok(self
            .conn()
            .query_row("SELECT id, timer_started_at FROM tasks WHERE timer_started_at IS NOT NULL LIMIT 1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?)
    }

    /// Temps total, chronomètre en cours compris.
    pub fn elapsed_secs(&self, task_id: i64) -> Result<i64> {
        let (spent, started): (i64, Option<String>) = self.conn().query_row(
            "SELECT time_spent_secs, timer_started_at FROM tasks WHERE id = ?1",
            [task_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let live = started
            .and_then(|s| time::parse_ts(&s))
            .map(|s| (chrono::Utc::now() - s).num_seconds().max(0))
            .unwrap_or(0);
        Ok(spent + live)
    }

    /// Ajout (ou retrait) manuel de temps.
    pub fn add_time(&mut self, task_id: i64, secs: i64) -> Result<()> {
        if secs == 0 {
            return Err(invalid("durée nulle"));
        }
        self.write(|tx, actor| {
            exists(tx, "tasks", task_id)?;
            tx.execute(
                "UPDATE tasks SET time_spent_secs = max(0, time_spent_secs + ?1), updated_at = ?2 WHERE id = ?3",
                params![secs, time::now(), task_id],
            )?;
            log(tx, actor, Event::new(task_id, "time_add").with_value(time::format_duration(secs)))
        })
    }
}
