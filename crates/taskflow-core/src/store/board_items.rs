//! Dessins des tableaux blancs : traits, formes, flèches, textes et liens entre tâches.

use rusqlite::{params, Row};

use super::tasks::exists;
use super::{check_color, Store};
use crate::error::{invalid, not_found};
use crate::model::BoardItem;
use crate::{time, Result};

pub const BOARD_ITEM_KINDS: [&str; 7] = ["stroke", "rect", "ellipse", "line", "arrow", "text", "link"];
const MAX_POINTS: usize = 20_000;
const SELECT: &str =
    "SELECT id, board_id, kind, points, x1, y1, x2, y2, color, width, text, from_task, to_task FROM board_items";

fn row(r: &Row) -> rusqlite::Result<BoardItem> {
    Ok(BoardItem {
        id: r.get(0)?,
        board_id: r.get(1)?,
        kind: r.get(2)?,
        points: r.get(3)?,
        x1: r.get(4)?,
        y1: r.get(5)?,
        x2: r.get(6)?,
        y2: r.get(7)?,
        color: r.get(8)?,
        width: r.get(9)?,
        text: r.get(10)?,
        from_task: r.get(11)?,
        to_task: r.get(12)?,
    })
}

/// Lit « x,y x,y … » ; ignore les couples invalides.
pub fn parse_points(s: &str) -> Vec<(f64, f64)> {
    s.split_whitespace()
        .filter_map(|p| {
            let (x, y) = p.split_once(',')?;
            Some((x.parse().ok()?, y.parse().ok()?))
        })
        .collect()
}

pub fn format_points(pts: &[(f64, f64)]) -> String {
    pts.iter().map(|(x, y)| format!("{x:.1},{y:.1}")).collect::<Vec<_>>().join(" ")
}

fn validate(item: &BoardItem) -> Result<BoardItem> {
    if !BOARD_ITEM_KINDS.contains(&item.kind.as_str()) {
        return Err(invalid(format!("type de dessin inconnu : {}", item.kind)));
    }
    if !(0.5..=40.0).contains(&item.width) {
        return Err(invalid("épaisseur hors limites"));
    }
    match item.kind.as_str() {
        "stroke" => {
            let n = parse_points(&item.points).len();
            if !(2..=MAX_POINTS).contains(&n) {
                return Err(invalid("trait vide ou trop long"));
            }
        }
        "text" if item.text.trim().is_empty() => return Err(invalid("texte vide")),
        "link" if item.from_task.is_none() || item.to_task.is_none() || item.from_task == item.to_task => {
            return Err(invalid("un lien relie deux tâches différentes"));
        }
        _ => {}
    }
    Ok(BoardItem { color: check_color(&item.color, "#1f2937"), text: item.text.trim().to_string(), ..item.clone() })
}

impl Store {
    pub fn board_items(&self, board_id: i64) -> Result<Vec<BoardItem>> {
        let mut st = self.conn().prepare_cached(&format!("{SELECT} WHERE board_id = ?1 ORDER BY id"))?;
        let rows = st.query_map([board_id], row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn add_board_item(&mut self, item: &BoardItem) -> Result<i64> {
        exists(self.conn(), "boards", item.board_id)?;
        let item = validate(item)?;
        for t in [item.from_task, item.to_task].into_iter().flatten() {
            exists(self.conn(), "tasks", t)?;
        }
        self.conn().execute(
            "INSERT INTO board_items (board_id, kind, points, x1, y1, x2, y2, color, width, text, from_task, to_task, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                item.board_id,
                item.kind,
                item.points,
                item.x1,
                item.y1,
                item.x2,
                item.y2,
                item.color,
                item.width,
                item.text,
                item.from_task,
                item.to_task,
                time::now()
            ],
        )?;
        Ok(self.conn().last_insert_rowid())
    }

    /// Déplace un dessin (les liens suivent leurs tâches et ne bougent pas seuls).
    pub fn move_board_item(&mut self, id: i64, dx: f64, dy: f64) -> Result<()> {
        let item = self
            .conn()
            .query_row(&format!("{SELECT} WHERE id = ?1"), [id], row)
            .map_err(|_| not_found(format!("dessin {id}")))?;
        let pts: Vec<(f64, f64)> = parse_points(&item.points).into_iter().map(|(x, y)| (x + dx, y + dy)).collect();
        self.conn().execute(
            "UPDATE board_items SET points = ?1, x1 = x1 + ?2, y1 = y1 + ?3, x2 = x2 + ?2, y2 = y2 + ?3 WHERE id = ?4",
            params![format_points(&pts), dx, dy, id],
        )?;
        Ok(())
    }

    pub fn delete_board_item(&mut self, id: i64) -> Result<()> {
        if self.conn().execute("DELETE FROM board_items WHERE id = ?1", [id])? == 0 {
            return Err(not_found(format!("dessin {id}")));
        }
        Ok(())
    }

    /// Annule le dernier dessin du tableau ; retourne son identifiant.
    pub fn undo_board_item(&mut self, board_id: i64) -> Result<Option<i64>> {
        let id: Option<i64> =
            self.conn().query_row("SELECT max(id) FROM board_items WHERE board_id = ?1", [board_id], |r| r.get(0))?;
        if let Some(id) = id {
            self.delete_board_item(id)?;
        }
        Ok(id)
    }

    pub fn clear_board_items(&mut self, board_id: i64) -> Result<usize> {
        Ok(self.conn().execute("DELETE FROM board_items WHERE board_id = ?1", [board_id])?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::testutil::store;
    use crate::NewTask;

    fn stroke(board_id: i64) -> BoardItem {
        BoardItem {
            board_id,
            kind: "stroke".into(),
            points: "10,10 20,25 30,40".into(),
            color: "#1F2937".into(),
            width: 3.0,
            ..Default::default()
        }
    }

    #[test]
    fn items_are_drawn_moved_undone_and_cleared() {
        let (_d, mut s) = store();
        let b = s.first_board().unwrap();
        let t1 = s.create_task(&NewTask { title: "A".into(), ..Default::default() }).unwrap();
        let t2 = s.create_task(&NewTask { title: "B".into(), ..Default::default() }).unwrap();
        let id = s.add_board_item(&stroke(b)).unwrap();
        s.move_board_item(id, 5.0, -5.0).unwrap();
        let items = s.board_items(b).unwrap();
        assert_eq!(parse_points(&items[0].points)[0], (15.0, 5.0));
        assert_eq!(items[0].color, "#1f2937");
        let link = BoardItem { kind: "link".into(), from_task: Some(t1), to_task: Some(t2), ..stroke(b) };
        s.add_board_item(&link).unwrap();
        assert!(s.add_board_item(&BoardItem { to_task: Some(t1), ..link.clone() }).is_err());
        assert!(s.add_board_item(&BoardItem { kind: "blob".into(), ..stroke(b) }).is_err());
        assert!(s.add_board_item(&BoardItem { points: "1,1".into(), ..stroke(b) }).is_err());
        assert_eq!(s.board_items(b).unwrap().len(), 2);
        s.undo_board_item(b).unwrap();
        assert_eq!(s.board_items(b).unwrap().len(), 1);
        assert_eq!(s.clear_board_items(b).unwrap(), 1);
    }

    #[test]
    fn summaries_count_subtasks() {
        let (_d, mut s) = store();
        let p = s.create_task(&NewTask { title: "Parent".into(), ..Default::default() }).unwrap();
        let c1 = s.create_task(&NewTask { title: "Enfant 1".into(), parent_id: Some(p), ..Default::default() }).unwrap();
        s.create_task(&NewTask { title: "Enfant 2".into(), parent_id: Some(p), ..Default::default() }).unwrap();
        let done = s.done_status().unwrap();
        s.set_status(c1, done).unwrap();
        let sum = s.task_summary(p).unwrap();
        assert_eq!((sum.subtasks_done, sum.subtasks_total), (1, 2));
    }
}
