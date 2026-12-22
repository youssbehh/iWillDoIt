//! Rappels. L'heure effective des rappels liés à l'échéance est calculée
//! au moment de la vérification : modifier l'échéance les décale donc tout seuls.

use chrono::{DateTime, Duration, Utc};
use rusqlite::{params, Connection, OptionalExtension};

use super::history::{log, Event};
use super::tasks::exists;
use super::{Actor, Store};
use crate::error::{invalid, not_found};
use crate::model::{DueReminder, Priority, Reminder, ReminderKind};
use crate::{time, Result};

fn effective_time(kind: ReminderKind, at: Option<&str>, offset: i64, due: Option<&str>, start: Option<&str>) -> Option<DateTime<Utc>> {
    match kind {
        ReminderKind::At => at.and_then(time::parse_ts),
        ReminderKind::OnDue => time::parse_ts(&time::local_to_utc(due?, start)?),
        ReminderKind::BeforeDue => time::parse_ts(&time::local_to_utc(due?, start)?).map(|d| d - Duration::minutes(offset)),
        ReminderKind::Overdue => {
            let next = chrono::NaiveDate::parse_from_str(due?, "%Y-%m-%d").ok()?.succ_opt()?;
            time::parse_ts(&time::local_to_utc(&next.format("%Y-%m-%d").to_string(), Some("09:00"))?)
        }
    }
}

pub(crate) fn add(conn: &Connection, actor: &Actor, task_id: i64, kind: ReminderKind, at: Option<String>, offset: i64) -> Result<i64> {
    exists(conn, "tasks", task_id)?;
    if kind == ReminderKind::At && at.as_deref().and_then(time::parse_ts).is_none() {
        return Err(invalid("un rappel ponctuel demande une date et une heure"));
    }
    if offset < 0 {
        return Err(invalid("le délai doit être positif"));
    }
    conn.execute(
        "INSERT INTO reminders (task_id, kind, remind_at, offset_minutes, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![task_id, kind.as_str(), at, offset, time::now()],
    )?;
    let id = conn.last_insert_rowid();
    log(conn, actor, Event::new(task_id, "reminder_add").with_value(kind.as_str()))?;
    Ok(id)
}

impl Store {
    pub fn list_reminders(&self, task_id: i64) -> Result<Vec<Reminder>> {
        let mut st = self.conn().prepare_cached(
            "SELECT id, task_id, kind, remind_at, offset_minutes, fired_at FROM reminders WHERE task_id = ?1 ORDER BY id",
        )?;
        let rows = st.query_map([task_id], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, task_id, kind, remind_at, offset_minutes, fired_at) = row?;
            out.push(Reminder { id, task_id, kind: ReminderKind::parse(&kind)?, remind_at, offset_minutes, fired_at });
        }
        Ok(out)
    }

    /// `at` : date-heure locale `AAAA-MM-JJ HH:MM` pour un rappel ponctuel.
    pub fn add_reminder(&mut self, task_id: i64, kind: ReminderKind, at_local: Option<&str>, offset_minutes: i64) -> Result<i64> {
        let at = match at_local {
            Some(s) => {
                let (d, t) = s.trim().split_once(' ').ok_or_else(|| invalid("format attendu : AAAA-MM-JJ HH:MM"))?;
                Some(time::local_to_utc(d, Some(t)).ok_or_else(|| invalid("date ou heure invalide"))?)
            }
            None => None,
        };
        self.write(|tx, actor| add(tx, actor, task_id, kind, at, offset_minutes))
    }

    pub fn delete_reminder(&mut self, id: i64) -> Result<()> {
        self.write(|tx, actor| {
            let task_id: i64 = tx
                .query_row("SELECT task_id FROM reminders WHERE id = ?1", [id], |r| r.get(0))
                .optional()?
                .ok_or_else(|| not_found(format!("rappel {id}")))?;
            tx.execute("DELETE FROM reminders WHERE id = ?1", [id])?;
            log(tx, actor, Event::new(task_id, "reminder_delete"))
        })
    }

    /// Rappels arrivés à échéance et non encore notifiés (tâches ouvertes uniquement).
    pub fn due_reminders(&self, now: DateTime<Utc>) -> Result<Vec<DueReminder>> {
        let mut st = self.conn().prepare_cached(
            "SELECT r.id, r.task_id, r.kind, r.remind_at, r.offset_minutes, t.title, t.due_date, t.start_time, t.priority
             FROM reminders r JOIN tasks t ON t.id = r.task_id JOIN statuses s ON s.id = t.status_id
             WHERE r.fired_at IS NULL AND t.deleted_at IS NULL AND s.is_done = 0",
        )?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, Option<String>>(6)?,
                r.get::<_, Option<String>>(7)?,
                r.get::<_, i64>(8)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (rid, task_id, kind, at, offset, title, due, start, prio) = row?;
            let kind = ReminderKind::parse(&kind)?;
            if let Some(when) = effective_time(kind, at.as_deref(), offset, due.as_deref(), start.as_deref()) {
                if when <= now {
                    out.push(DueReminder { reminder_id: rid, task_id, title, kind, due_date: due, priority: Priority::from_i64(prio) });
                }
            }
        }
        Ok(out)
    }

    pub fn mark_reminder_fired(&mut self, id: i64) -> Result<()> {
        self.conn().execute("UPDATE reminders SET fired_at = ?1 WHERE id = ?2", params![time::now(), id])?;
        Ok(())
    }

    /// Rappels par défaut (paramètre global) pour une tâche avec échéance.
    pub fn apply_default_reminders(&mut self, task_id: i64) -> Result<()> {
        let kinds = self.setting_or("reminders.defaults", "on_due,overdue");
        let before = self.setting_i64("reminders.before_minutes", 60);
        let existing: Vec<ReminderKind> = self.list_reminders(task_id)?.into_iter().map(|r| r.kind).collect();
        let has_due: bool = self
            .conn()
            .query_row("SELECT due_date IS NOT NULL FROM tasks WHERE id = ?1", [task_id], |r| r.get(0))?;
        if !has_due {
            return Ok(());
        }
        for k in kinds.split(',').filter(|k| !k.trim().is_empty()) {
            let kind = ReminderKind::parse(k.trim())?;
            if kind != ReminderKind::At && !existing.contains(&kind) {
                let offset = if kind == ReminderKind::BeforeDue { before } else { 0 };
                self.write(|tx, _| add(tx, &Actor::system(), task_id, kind, None, offset))?;
            }
        }
        Ok(())
    }
}

/// Une échéance modifiée réarme les rappels qui en dépendent.
pub(crate) fn rearm_due_reminders(conn: &Connection, task_id: i64) -> Result<()> {
    conn.execute("UPDATE reminders SET fired_at = NULL WHERE task_id = ?1 AND kind <> 'at'", [task_id])?;
    Ok(())
}
