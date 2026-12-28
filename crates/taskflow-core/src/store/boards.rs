//! Tableaux blancs (post-it) : disposition libre sauvegardée automatiquement.

use rusqlite::{params, OptionalExtension};

use super::tasks::exists;
use super::{check_color, Store};
use crate::error::{invalid, not_found};
use crate::model::{Board, BoardCard, BoardGroup, Priority};
use crate::{time, Result};

pub const POSTIT_COLORS: [&str; 6] = ["#fde68a", "#fbcfe8", "#bfdbfe", "#bbf7d0", "#ddd6fe", "#fed7aa"];

impl Store {
    pub fn list_boards(&self) -> Result<Vec<Board>> {
        let mut st = self.conn().prepare_cached("SELECT id, name, pan_x, pan_y, zoom, created_at FROM boards ORDER BY id")?;
        let rows = st.query_map([], |r| {
            Ok(Board { id: r.get(0)?, name: r.get(1)?, pan_x: r.get(2)?, pan_y: r.get(3)?, zoom: r.get(4)?, created_at: r.get(5)? })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get_board(&self, id: i64) -> Result<Board> {
        self.list_boards()?.into_iter().find(|b| b.id == id).ok_or_else(|| not_found(format!("tableau {id}")))
    }

    pub fn create_board(&mut self, name: &str) -> Result<i64> {
        let name = name.trim();
        if name.is_empty() {
            return Err(invalid("le nom du tableau est obligatoire"));
        }
        self.conn().execute("INSERT INTO boards (name, created_at) VALUES (?1, ?2)", params![name, time::now()])?;
        Ok(self.conn().last_insert_rowid())
    }

    pub fn rename_board(&mut self, id: i64, name: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return Err(invalid("le nom du tableau est obligatoire"));
        }
        if self.conn().execute("UPDATE boards SET name = ?1 WHERE id = ?2", params![name, id])? == 0 {
            return Err(not_found(format!("tableau {id}")));
        }
        Ok(())
    }

    pub fn delete_board(&mut self, id: i64) -> Result<()> {
        if self.conn().execute("DELETE FROM boards WHERE id = ?1", [id])? == 0 {
            return Err(not_found(format!("tableau {id}")));
        }
        Ok(())
    }

    pub fn save_board_view(&mut self, id: i64, pan_x: f64, pan_y: f64, zoom: f64) -> Result<()> {
        self.conn().execute(
            "UPDATE boards SET pan_x = ?1, pan_y = ?2, zoom = ?3 WHERE id = ?4",
            params![pan_x, pan_y, zoom.clamp(0.2, 3.0), id],
        )?;
        Ok(())
    }

    pub fn board_cards(&self, board_id: i64) -> Result<Vec<BoardCard>> {
        let mut st = self.conn().prepare_cached(
            "SELECT c.board_id, c.task_id, t.title, t.priority, s.name, s.is_done,
                (SELECT count(*) FROM steps x WHERE x.task_id = t.id AND x.done = 1),
                (SELECT count(*) FROM steps x WHERE x.task_id = t.id),
                c.x, c.y, c.w, c.h, c.color, c.z, t.due_date,
                (SELECT count(*) FROM attachments a WHERE a.task_id = t.id),
                (SELECT count(*) FROM tasks k JOIN statuses ks ON ks.id = k.status_id WHERE k.parent_id = t.id AND k.deleted_at IS NULL AND ks.is_done = 1),
                (SELECT count(*) FROM tasks k WHERE k.parent_id = t.id AND k.deleted_at IS NULL),
                (SELECT group_concat(g.name, char(31)) FROM task_tags tt JOIN tags g ON g.id = tt.tag_id WHERE tt.task_id = t.id)
             FROM board_cards c JOIN tasks t ON t.id = c.task_id JOIN statuses s ON s.id = t.status_id
             WHERE c.board_id = ?1 AND t.deleted_at IS NULL ORDER BY c.z, t.id",
        )?;
        let rows = st.query_map([board_id], |r| {
            Ok(BoardCard {
                board_id: r.get(0)?,
                task_id: r.get(1)?,
                title: r.get(2)?,
                priority: Priority::from_i64(r.get(3)?),
                status: r.get(4)?,
                is_done: r.get(5)?,
                steps_done: r.get(6)?,
                steps_total: r.get(7)?,
                x: r.get(8)?,
                y: r.get(9)?,
                w: r.get(10)?,
                h: r.get(11)?,
                color: r.get(12)?,
                z: r.get(13)?,
                due_date: r.get(14)?,
                attachment_count: r.get(15)?,
                subtasks_done: r.get(16)?,
                subtasks_total: r.get(17)?,
                tags: r
                    .get::<_, Option<String>>(18)?
                    .map(|s| s.split('\u{1f}').map(str::to_string).collect())
                    .unwrap_or_default(),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn add_card(&mut self, board_id: i64, task_id: i64, x: f64, y: f64) -> Result<()> {
        exists(self.conn(), "boards", board_id)?;
        exists(self.conn(), "tasks", task_id)?;
        let z: i64 = self.conn().query_row("SELECT coalesce(max(z), 0) + 1 FROM board_cards WHERE board_id = ?1", [board_id], |r| r.get(0))?;
        let color = POSTIT_COLORS[(task_id as usize) % POSTIT_COLORS.len()];
        self.conn().execute(
            "INSERT OR IGNORE INTO board_cards (board_id, task_id, x, y, color, z) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![board_id, task_id, x, y, color, z],
        )?;
        Ok(())
    }

    /// Ajoute en grille toutes les tâches ouvertes absentes du tableau.
    pub fn add_open_tasks_to_board(&mut self, board_id: i64) -> Result<usize> {
        let ids: Vec<i64> = self
            .conn()
            .prepare(
                "SELECT t.id FROM tasks t JOIN statuses s ON s.id = t.status_id
                 WHERE t.deleted_at IS NULL AND s.is_done = 0 AND t.parent_id IS NULL
                   AND t.id NOT IN (SELECT task_id FROM board_cards WHERE board_id = ?1)
                 ORDER BY t.priority DESC, t.id",
            )?
            .query_map([board_id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let start: f64 = self
            .conn()
            .query_row("SELECT coalesce(max(y + h), 0) + 40 FROM board_cards WHERE board_id = ?1", [board_id], |r| r.get(0))?;
        for (i, id) in ids.iter().enumerate() {
            let (col, row) = ((i % 5) as f64, (i / 5) as f64);
            self.add_card(board_id, *id, 40.0 + col * 230.0, start + row * 170.0)?;
        }
        Ok(ids.len())
    }

    pub fn move_card(&mut self, board_id: i64, task_id: i64, x: f64, y: f64) -> Result<()> {
        let z: i64 = self.conn().query_row("SELECT coalesce(max(z), 0) + 1 FROM board_cards WHERE board_id = ?1", [board_id], |r| r.get(0))?;
        self.conn().execute(
            "UPDATE board_cards SET x = ?1, y = ?2, z = ?3 WHERE board_id = ?4 AND task_id = ?5",
            params![x, y, z, board_id, task_id],
        )?;
        Ok(())
    }

    pub fn resize_card(&mut self, board_id: i64, task_id: i64, w: f64, h: f64) -> Result<()> {
        self.conn().execute(
            "UPDATE board_cards SET w = ?1, h = ?2 WHERE board_id = ?3 AND task_id = ?4",
            params![w.clamp(120.0, 800.0), h.clamp(80.0, 800.0), board_id, task_id],
        )?;
        Ok(())
    }

    pub fn set_card_color(&mut self, board_id: i64, task_id: i64, color: &str) -> Result<()> {
        self.conn().execute(
            "UPDATE board_cards SET color = ?1 WHERE board_id = ?2 AND task_id = ?3",
            params![check_color(color, "#fde68a"), board_id, task_id],
        )?;
        Ok(())
    }

    pub fn remove_card(&mut self, board_id: i64, task_id: i64) -> Result<()> {
        self.conn().execute("DELETE FROM board_cards WHERE board_id = ?1 AND task_id = ?2", params![board_id, task_id])?;
        Ok(())
    }

    pub fn board_groups(&self, board_id: i64) -> Result<Vec<BoardGroup>> {
        let mut st = self
            .conn()
            .prepare_cached("SELECT id, board_id, name, x, y, w, h, color FROM board_groups WHERE board_id = ?1 ORDER BY id")?;
        let rows = st.query_map([board_id], |r| {
            Ok(BoardGroup { id: r.get(0)?, board_id: r.get(1)?, name: r.get(2)?, x: r.get(3)?, y: r.get(4)?, w: r.get(5)?, h: r.get(6)?, color: r.get(7)? })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn add_group(&mut self, board_id: i64, name: &str, x: f64, y: f64) -> Result<i64> {
        exists(self.conn(), "boards", board_id)?;
        self.conn().execute(
            "INSERT INTO board_groups (board_id, name, x, y) VALUES (?1, ?2, ?3, ?4)",
            params![board_id, name.trim(), x, y],
        )?;
        Ok(self.conn().last_insert_rowid())
    }

    pub fn update_group(&mut self, g: &BoardGroup) -> Result<()> {
        let n = self.conn().execute(
            "UPDATE board_groups SET name = ?1, x = ?2, y = ?3, w = ?4, h = ?5, color = ?6 WHERE id = ?7",
            params![g.name.trim(), g.x, g.y, g.w.max(120.0), g.h.max(80.0), check_color(&g.color, "#e2e8f0"), g.id],
        )?;
        if n == 0 {
            return Err(not_found(format!("groupe {}", g.id)));
        }
        Ok(())
    }

    pub fn delete_group(&mut self, id: i64) -> Result<()> {
        self.conn().execute("DELETE FROM board_groups WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn first_board(&mut self) -> Result<i64> {
        let id: Option<i64> = self.conn().query_row("SELECT id FROM boards ORDER BY id LIMIT 1", [], |r| r.get(0)).optional()?;
        match id {
            Some(id) => Ok(id),
            None => self.create_board("Mon tableau"),
        }
    }
}
