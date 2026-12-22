use rusqlite::{params, OptionalExtension, Row};

use super::history::{log, Event};
use super::search::reindex;
use super::tasks::{clean_title, exists, touch};
use super::Store;
use crate::error::not_found;
use crate::model::Step;
use crate::{time, Result};

fn row(r: &Row) -> rusqlite::Result<Step> {
    Ok(Step {
        id: r.get(0)?,
        task_id: r.get(1)?,
        title: r.get(2)?,
        description: r.get(3)?,
        done: r.get(4)?,
        due_date: r.get(5)?,
        position: r.get(6)?,
        created_at: r.get(7)?,
        updated_at: r.get(8)?,
        completed_at: r.get(9)?,
    })
}

const SELECT: &str = "SELECT id, task_id, title, description, done, due_date, position, created_at, updated_at, completed_at FROM steps";

/// Modification partielle d'une étape.
#[derive(Debug, Clone, Default)]
pub struct StepPatch {
    pub title: Option<String>,
    pub description: Option<String>,
    pub done: Option<bool>,
    pub due_date: Option<Option<String>>,
}

impl Store {
    pub fn list_steps(&self, task_id: i64) -> Result<Vec<Step>> {
        let mut st = self.conn().prepare_cached(&format!("{SELECT} WHERE task_id = ?1 ORDER BY position, id"))?;
        let rows = st.query_map([task_id], row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get_step(&self, id: i64) -> Result<Step> {
        self.conn()
            .prepare_cached(&format!("{SELECT} WHERE id = ?1"))?
            .query_row([id], row)
            .optional()?
            .ok_or_else(|| not_found(format!("étape {id}")))
    }

    pub fn add_step(&mut self, task_id: i64, title: &str, description: &str, due_date: Option<String>) -> Result<i64> {
        let title = clean_title(title)?;
        let due = time::check_date(due_date)?;
        self.write(|tx, actor| {
            exists(tx, "tasks", task_id)?;
            let pos: i64 =
                tx.query_row("SELECT coalesce(max(position), -1) + 1 FROM steps WHERE task_id = ?1", [task_id], |r| r.get(0))?;
            let now = time::now();
            tx.execute(
                "INSERT INTO steps (task_id, title, description, due_date, position, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
                params![task_id, title, description, due, pos, now],
            )?;
            let id = tx.last_insert_rowid();
            log(tx, actor, Event::new(task_id, "step_add").with_value(title.clone()))?;
            touch(tx, task_id)?;
            reindex(tx, task_id)?;
            Ok(id)
        })
    }

    pub fn update_step(&mut self, id: i64, p: &StepPatch) -> Result<()> {
        let cur = self.get_step(id)?;
        let title = p.title.as_deref().map(clean_title).transpose()?;
        let due = p.due_date.clone().map(time::check_date).transpose()?;
        self.write(|tx, actor| {
            let now = time::now();
            if let Some(t) = title.filter(|t| *t != cur.title) {
                tx.execute("UPDATE steps SET title = ?1 WHERE id = ?2", params![t, id])?;
                log(tx, actor, Event::change(cur.task_id, "step_title", Some(cur.title.clone()), Some(t)))?;
            }
            if let Some(d) = p.description.as_ref().filter(|d| **d != cur.description) {
                tx.execute("UPDATE steps SET description = ?1 WHERE id = ?2", params![d, id])?;
                log(tx, actor, Event::change(cur.task_id, "step_description", Some(cur.title.clone()), Some(d.clone())))?;
            }
            if let Some(d) = due.filter(|d| *d != cur.due_date) {
                tx.execute("UPDATE steps SET due_date = ?1 WHERE id = ?2", params![d, id])?;
                log(tx, actor, Event::change(cur.task_id, "step_due_date", cur.due_date.clone(), d))?;
            }
            if let Some(done) = p.done.filter(|d| *d != cur.done) {
                let completed = if done { Some(now.clone()) } else { None };
                tx.execute("UPDATE steps SET done = ?1, completed_at = ?2 WHERE id = ?3", params![done, completed, id])?;
                let action = if done { "step_done" } else { "step_undone" };
                log(tx, actor, Event::new(cur.task_id, action).with_value(cur.title.clone()))?;
            }
            tx.execute("UPDATE steps SET updated_at = ?1 WHERE id = ?2", params![now, id])?;
            touch(tx, cur.task_id)?;
            reindex(tx, cur.task_id)?;
            Ok(())
        })
    }

    pub fn set_step_done(&mut self, id: i64, done: bool) -> Result<()> {
        self.update_step(id, &StepPatch { done: Some(done), ..Default::default() })
    }

    pub fn delete_step(&mut self, id: i64) -> Result<()> {
        let cur = self.get_step(id)?;
        self.write(|tx, actor| {
            tx.execute("DELETE FROM steps WHERE id = ?1", [id])?;
            log(tx, actor, Event::new(cur.task_id, "step_delete").with_value(cur.title.clone()))?;
            touch(tx, cur.task_id)?;
            reindex(tx, cur.task_id)
        })
    }

    /// Réordonne les étapes selon la liste d'identifiants fournie.
    pub fn reorder_steps(&mut self, task_id: i64, ordered_ids: &[i64]) -> Result<()> {
        self.write(|tx, actor| {
            let mut st = tx.prepare("UPDATE steps SET position = ?1 WHERE id = ?2 AND task_id = ?3")?;
            for (i, id) in ordered_ids.iter().enumerate() {
                if st.execute(params![i as i64, id, task_id])? == 0 {
                    return Err(not_found(format!("étape {id} de la tâche {task_id}")));
                }
            }
            log(tx, actor, Event::new(task_id, "step_reorder"))?;
            touch(tx, task_id)
        })
    }

    /// Déplace une étape d'un cran (delta = -1 vers le haut, +1 vers le bas).
    pub fn move_step(&mut self, id: i64, delta: i64) -> Result<()> {
        let step = self.get_step(id)?;
        let mut ids: Vec<i64> = self.list_steps(step.task_id)?.iter().map(|s| s.id).collect();
        let Some(i) = ids.iter().position(|x| *x == id) else { return Ok(()) };
        let j = (i as i64 + delta).clamp(0, ids.len() as i64 - 1) as usize;
        if i == j {
            return Ok(());
        }
        ids.swap(i, j);
        self.reorder_steps(step.task_id, &ids)
    }
}

#[cfg(test)]
mod tests {
    use crate::model::NewTask;
    use crate::store::testutil::store;

    #[test]
    fn progress_and_reorder() {
        let (_d, mut s) = store();
        let steps = ["Analyser le besoin", "Concevoir la base", "Backend", "Interface", "Tests"];
        let id = s
            .create_task(&NewTask { title: "Fonctionnalité".into(), steps: steps.iter().map(|x| x.to_string()).collect(), ..Default::default() })
            .unwrap();
        let list = s.list_steps(id).unwrap();
        assert_eq!(list.len(), 5);
        s.set_step_done(list[0].id, true).unwrap();
        s.set_step_done(list[1].id, true).unwrap();
        let sum = s.task_summary(id).unwrap();
        assert_eq!((sum.steps_done, sum.steps_total, sum.progress_percent()), (2, 5, 40));
        s.move_step(list[4].id, -1).unwrap();
        let titles: Vec<String> = s.list_steps(id).unwrap().into_iter().map(|x| x.title).collect();
        assert_eq!(titles[3], "Tests");
        s.delete_step(list[2].id).unwrap();
        assert_eq!(s.list_steps(id).unwrap().len(), 4);
        let hist = s.task_history(id).unwrap();
        assert!(hist.iter().any(|h| h.action == "step_done"));
        assert!(hist.iter().any(|h| h.action == "step_delete"));
    }
}
