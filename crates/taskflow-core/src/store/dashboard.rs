use super::Store;
use crate::model::{Dashboard, Priority, Sort, TaskQuery, View};
use crate::{time, Result};

impl Store {
    pub fn dashboard(&self) -> Result<Dashboard> {
        let today = time::today_str();
        let c = self.conn();
        let count = |sql: &str| -> Result<i64> { Ok(c.query_row(sql, [&today], |r| r.get(0))?) };
        let open_where = "FROM tasks t JOIN statuses s ON s.id = t.status_id WHERE t.deleted_at IS NULL AND s.is_done = 0 AND ?1 = ?1";
        let week_ago = (chrono::Utc::now() - chrono::Duration::days(7)).to_rfc3339();
        let mut by_status = Vec::new();
        {
            let mut st = c.prepare_cached(
                "SELECT s.name, count(t.id) FROM statuses s LEFT JOIN tasks t ON t.status_id = s.id AND t.deleted_at IS NULL
                 WHERE s.is_archived = 0 GROUP BY s.id ORDER BY s.position",
            )?;
            for r in st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))? {
                by_status.push(r?);
            }
        }
        Ok(Dashboard {
            open_tasks: count(&format!("SELECT count(*) {open_where}"))?,
            in_progress: count(&format!("SELECT count(*) {open_where} AND s.id <> (SELECT id FROM statuses WHERE is_done = 0 AND is_archived = 0 ORDER BY position LIMIT 1)"))?,
            due_today: count(&format!("SELECT count(*) {open_where} AND t.due_date = ?1"))?,
            overdue: count(&format!("SELECT count(*) {open_where} AND t.due_date < ?1"))?,
            urgent: count(&format!("SELECT count(*) {open_where} AND t.priority >= {}", Priority::Urgent.as_i64()))?,
            done_last_7_days: c.query_row(
                "SELECT count(*) FROM tasks WHERE deleted_at IS NULL AND completed_at >= ?1",
                [&week_ago],
                |r| r.get(0),
            )?,
            clients: c.query_row("SELECT count(*) FROM clients", [], |r| r.get(0))?,
            projects: c.query_row("SELECT count(*) FROM projects WHERE status <> 'archived'", [], |r| r.get(0))?,
            by_status,
            top_urgent: self.list_tasks(&TaskQuery { view: View::Urgent, limit: Some(10), ..Default::default() })?,
            due_soon: self.list_tasks(&TaskQuery { view: View::Upcoming, sort: Sort::Due, limit: Some(10), ..Default::default() })?,
        })
    }
}
