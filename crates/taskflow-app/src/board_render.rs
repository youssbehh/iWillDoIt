//! Géométrie du tableau blanc : tracés à afficher, liens entre post-it,
//! détection du dessin sous le curseur et export SVG.

use taskflow_core::store::parse_points;
use taskflow_core::{BoardCard, BoardItem};

use crate::ItemRow;

type Pt = (f64, f64);

struct Shape {
    commands: String,
    min: Pt,
    max: Pt,
}

fn rect_of(c: &BoardCard) -> (Pt, Pt) {
    ((c.x, c.y), (c.x + c.w, c.y + c.h))
}

pub fn font_size(width: f64) -> f64 {
    10.0 + width * 2.0
}

fn text_box(it: &BoardItem) -> (Pt, Pt) {
    let fs = font_size(it.width);
    let longest = it.text.lines().map(|l| l.chars().count()).max().unwrap_or(1) as f64;
    let lines = it.text.lines().count().max(1) as f64;
    ((it.x1, it.y1), (it.x1 + longest * fs * 0.62 + 8.0, it.y1 + lines * fs * 1.4 + 4.0))
}

/// Point du bord du rectangle (centre `c`, demi-tailles `hw`, `hh`) dans la direction de `to`.
fn border_point(c: Pt, hw: f64, hh: f64, to: Pt) -> Pt {
    let (dx, dy) = (to.0 - c.0, to.1 - c.1);
    if dx.abs() < 1e-6 && dy.abs() < 1e-6 {
        return c;
    }
    let t = (hw / dx.abs().max(1e-6)).min(hh / dy.abs().max(1e-6));
    (c.0 + dx * t, c.1 + dy * t)
}

fn link_ends(it: &BoardItem, cards: &[BoardCard]) -> Option<(Pt, Pt)> {
    let a = cards.iter().find(|c| Some(c.task_id) == it.from_task)?;
    let b = cards.iter().find(|c| Some(c.task_id) == it.to_task)?;
    let ca = (a.x + a.w / 2.0, a.y + a.h / 2.0);
    let cb = (b.x + b.w / 2.0, b.y + b.h / 2.0);
    let pa = border_point(ca, a.w / 2.0 + 4.0, a.h / 2.0 + 4.0, cb);
    let pb = border_point(cb, b.w / 2.0 + 6.0, b.h / 2.0 + 6.0, ca);
    Some((pa, pb))
}

fn arrow_head(from: Pt, to: Pt, width: f64) -> String {
    let a = (to.1 - from.1).atan2(to.0 - from.0);
    let len = 12.0 + width * 1.5;
    let h1 = (to.0 - len * (a - 0.45).cos(), to.1 - len * (a - 0.45).sin());
    let h2 = (to.0 - len * (a + 0.45).cos(), to.1 - len * (a + 0.45).sin());
    format!(" M {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1}", h1.0, h1.1, to.0, to.1, h2.0, h2.1)
}

fn bounds(pts: &[Pt]) -> (Pt, Pt) {
    let mut min = (f64::MAX, f64::MAX);
    let mut max = (f64::MIN, f64::MIN);
    for p in pts {
        min = (min.0.min(p.0), min.1.min(p.1));
        max = (max.0.max(p.0), max.1.max(p.1));
    }
    (min, max)
}

fn shape(it: &BoardItem, cards: &[BoardCard]) -> Option<Shape> {
    let (a, b) = ((it.x1, it.y1), (it.x2, it.y2));
    let (lo, hi) = ((a.0.min(b.0), a.1.min(b.1)), (a.0.max(b.0), a.1.max(b.1)));
    match it.kind.as_str() {
        "stroke" => {
            let pts = parse_points(&it.points);
            let first = pts.first()?;
            let mut cmd = format!("M {:.1} {:.1}", first.0, first.1);
            for p in &pts[1..] {
                cmd.push_str(&format!(" L {:.1} {:.1}", p.0, p.1));
            }
            let (min, max) = bounds(&pts);
            Some(Shape { commands: cmd, min, max })
        }
        "rect" => Some(Shape {
            commands: format!("M {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} Z", lo.0, lo.1, hi.0, lo.1, hi.0, hi.1, lo.0, hi.1),
            min: lo,
            max: hi,
        }),
        "ellipse" => {
            let (rx, ry) = (((hi.0 - lo.0) / 2.0).max(0.5), ((hi.1 - lo.1) / 2.0).max(0.5));
            let cy = lo.1 + ry;
            Some(Shape {
                commands: format!(
                    "M {:.1} {cy:.1} A {rx:.1} {ry:.1} 0 1 0 {:.1} {cy:.1} A {rx:.1} {ry:.1} 0 1 0 {:.1} {cy:.1} Z",
                    lo.0, hi.0, lo.0
                ),
                min: lo,
                max: hi,
            })
        }
        "line" => Some(Shape { commands: format!("M {:.1} {:.1} L {:.1} {:.1}", a.0, a.1, b.0, b.1), min: lo, max: hi }),
        "arrow" => Some(Shape {
            commands: format!("M {:.1} {:.1} L {:.1} {:.1}{}", a.0, a.1, b.0, b.1, arrow_head(a, b, it.width)),
            min: lo,
            max: hi,
        }),
        "link" => {
            let (pa, pb) = link_ends(it, cards)?;
            let (min, max) = bounds(&[pa, pb]);
            Some(Shape {
                commands: format!("M {:.1} {:.1} L {:.1} {:.1}{}", pa.0, pa.1, pb.0, pb.1, arrow_head(pa, pb, it.width)),
                min,
                max,
            })
        }
        _ => None,
    }
}

pub fn item_rows(items: &[BoardItem], cards: &[BoardCard]) -> Vec<ItemRow> {
    let color = crate::convert::color;
    items
        .iter()
        .filter_map(|it| {
            if it.kind == "text" {
                let (lo, hi) = text_box(it);
                return Some(ItemRow {
                    id: it.id as i32,
                    is_text: true,
                    commands: Default::default(),
                    x: lo.0 as f32,
                    y: lo.1 as f32,
                    w: (hi.0 - lo.0) as f32,
                    h: (hi.1 - lo.1) as f32,
                    stroke: color(&it.color),
                    stroke_width: it.width as f32,
                    text: it.text.clone().into(),
                    font_size: font_size(it.width) as f32,
                });
            }
            let s = shape(it, cards)?;
            let pad = it.width + 16.0;
            Some(ItemRow {
                id: it.id as i32,
                is_text: false,
                commands: s.commands.into(),
                x: (s.min.0 - pad) as f32,
                y: (s.min.1 - pad) as f32,
                w: (s.max.0 - s.min.0 + 2.0 * pad) as f32,
                h: (s.max.1 - s.min.1 + 2.0 * pad) as f32,
                stroke: color(&it.color),
                stroke_width: it.width as f32,
                text: Default::default(),
                font_size: 0.0,
            })
        })
        .collect()
}

fn seg_dist(p: Pt, a: Pt, b: Pt) -> f64 {
    let (vx, vy) = (b.0 - a.0, b.1 - a.1);
    let len2 = vx * vx + vy * vy;
    let t = if len2 == 0.0 { 0.0 } else { (((p.0 - a.0) * vx + (p.1 - a.1) * vy) / len2).clamp(0.0, 1.0) };
    let (qx, qy) = (a.0 + t * vx, a.1 + t * vy);
    ((p.0 - qx).powi(2) + (p.1 - qy).powi(2)).sqrt()
}

fn polyline_dist(p: Pt, pts: &[Pt]) -> f64 {
    pts.windows(2).map(|w| seg_dist(p, w[0], w[1])).fold(f64::MAX, f64::min)
}

/// Dessin le plus récent sous le point, s'il y en a un.
pub fn hit(items: &[BoardItem], cards: &[BoardCard], p: Pt) -> Option<i64> {
    items.iter().rev().find_map(|it| {
        let tol = (it.width / 2.0 + 6.0).max(8.0);
        let (a, b) = ((it.x1, it.y1), (it.x2, it.y2));
        let (lo, hi) = ((a.0.min(b.0), a.1.min(b.1)), (a.0.max(b.0), a.1.max(b.1)));
        let touched = match it.kind.as_str() {
            "stroke" => polyline_dist(p, &parse_points(&it.points)) <= tol,
            "line" | "arrow" => seg_dist(p, a, b) <= tol,
            "link" => link_ends(it, cards).is_some_and(|(pa, pb)| seg_dist(p, pa, pb) <= tol),
            "rect" => p.0 >= lo.0 - tol && p.0 <= hi.0 + tol && p.1 >= lo.1 - tol && p.1 <= hi.1 + tol,
            "ellipse" => {
                let (rx, ry) = (((hi.0 - lo.0) / 2.0).max(1.0) + tol, ((hi.1 - lo.1) / 2.0).max(1.0) + tol);
                let (cx, cy) = ((lo.0 + hi.0) / 2.0, (lo.1 + hi.1) / 2.0);
                ((p.0 - cx) / rx).powi(2) + ((p.1 - cy) / ry).powi(2) <= 1.0
            }
            "text" => {
                let (l, h) = text_box(it);
                p.0 >= l.0 && p.0 <= h.0 && p.1 >= l.1 && p.1 <= h.1
            }
            _ => false,
        };
        touched.then_some(it.id)
    })
}

/// Post-it sous le point (le plus haut d'abord).
pub fn card_at(cards: &[BoardCard], p: Pt) -> Option<i64> {
    cards.iter().rev().find(|c| p.0 >= c.x && p.0 <= c.x + c.w && p.1 >= c.y && p.1 <= c.y + c.h).map(|c| c.task_id)
}

/// Première place libre sur une grille, pour poser un nouveau post-it.
pub fn free_slot(cards: &[BoardCard]) -> Pt {
    for row in 0..200 {
        for col in 0..8 {
            let (x, y) = (40.0 + col as f64 * 230.0, 40.0 + row as f64 * 170.0);
            let busy = cards.iter().any(|c| x < c.x + c.w && x + 200.0 > c.x && y < c.y + c.h && y + 140.0 > c.y);
            if !busy {
                return (x, y);
            }
        }
    }
    (40.0, 40.0)
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn wrap(s: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for w in s.split_whitespace() {
        if !cur.is_empty() && cur.chars().count() + 1 + w.chars().count() > width {
            lines.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(w);
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// Tout le tableau (post-it et dessins) en SVG, lisible par un navigateur ou un éditeur.
pub fn svg(cards: &[BoardCard], items: &[BoardItem], subtitle: impl Fn(&BoardCard) -> String) -> String {
    let mut pts: Vec<Pt> = cards.iter().flat_map(|c| [rect_of(c).0, rect_of(c).1]).collect();
    for it in items {
        if it.kind == "text" {
            let (l, h) = text_box(it);
            pts.extend([l, h]);
        } else if let Some(s) = shape(it, cards) {
            pts.extend([s.min, s.max]);
        }
    }
    let (min, max) = if pts.is_empty() { ((0.0, 0.0), (800.0, 600.0)) } else { bounds(&pts) };
    let (ox, oy) = (min.0 - 40.0, min.1 - 40.0);
    let (w, h) = (max.0 - min.0 + 80.0, max.1 - min.1 + 80.0);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{ox:.0} {oy:.0} {w:.0} {h:.0}\" width=\"{w:.0}\" height=\"{h:.0}\" font-family=\"Segoe UI, Arial, sans-serif\">\n<rect x=\"{ox:.0}\" y=\"{oy:.0}\" width=\"{w:.0}\" height=\"{h:.0}\" fill=\"#fbfaf7\"/>\n"
    );
    for c in cards {
        out.push_str(&format!(
            "<g><rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"4\" fill=\"{}\" stroke=\"#00000022\"/>\n",
            c.x,
            c.y,
            c.w,
            c.h,
            esc(&c.color)
        ));
        for (i, line) in wrap(&c.title, ((c.w - 20.0) / 8.0).max(8.0) as usize).iter().take(4).enumerate() {
            out.push_str(&format!(
                "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"14\" fill=\"#1f2937\">{}</text>\n",
                c.x + 10.0,
                c.y + 28.0 + i as f64 * 18.0,
                esc(line)
            ));
        }
        out.push_str(&format!(
            "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"10\" fill=\"#4b5563\">{}</text></g>\n",
            c.x + 10.0,
            c.y + c.h - 10.0,
            esc(&subtitle(c))
        ));
    }
    for it in items {
        if it.kind == "text" {
            let fs = font_size(it.width);
            for (i, line) in it.text.lines().enumerate() {
                out.push_str(&format!(
                    "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"{fs:.0}\" font-weight=\"600\" fill=\"{}\">{}</text>\n",
                    it.x1,
                    it.y1 + fs * (1.0 + i as f64 * 1.4),
                    esc(&it.color),
                    esc(line)
                ));
            }
        } else if let Some(s) = shape(it, cards) {
            out.push_str(&format!(
                "<path d=\"{}\" stroke=\"{}\" stroke-width=\"{:.1}\" fill=\"none\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>\n",
                s.commands,
                esc(&it.color),
                it.width
            ));
        }
    }
    out.push_str("</svg>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(id: i64, x: f64, y: f64) -> BoardCard {
        BoardCard {
            board_id: 1,
            task_id: id,
            title: format!("Tâche {id}"),
            priority: Default::default(),
            status: "À faire".into(),
            is_done: false,
            steps_done: 0,
            steps_total: 0,
            x,
            y,
            w: 200.0,
            h: 140.0,
            color: "#fde68a".into(),
            z: 0,
            due_date: None,
            attachment_count: 0,
            subtasks_done: 0,
            subtasks_total: 0,
            tags: vec![],
        }
    }

    #[test]
    fn links_join_card_borders_and_are_hit() {
        let cards = [card(1, 0.0, 0.0), card(2, 400.0, 0.0)];
        let link = BoardItem { id: 7, kind: "link".into(), from_task: Some(1), to_task: Some(2), width: 2.0, ..Default::default() };
        let (a, b) = link_ends(&link, &cards).unwrap();
        assert!((a.0 - 204.0).abs() < 0.01 && (b.0 - 394.0).abs() < 0.01);
        assert_eq!(hit(&[link.clone()], &cards, (300.0, 71.0)), Some(7));
        assert_eq!(hit(&[link], &cards, (300.0, 120.0)), None);
    }

    #[test]
    fn strokes_and_shapes_are_hit_and_exported() {
        let stroke = BoardItem { id: 1, kind: "stroke".into(), points: "0,0 100,0".into(), width: 3.0, color: "#000000".into(), ..Default::default() };
        let rect = BoardItem { id: 2, kind: "rect".into(), x1: 200.0, y1: 200.0, x2: 300.0, y2: 260.0, width: 3.0, color: "#ff0000".into(), ..Default::default() };
        let items = [stroke, rect];
        assert_eq!(hit(&items, &[], (50.0, 3.0)), Some(1));
        assert_eq!(hit(&items, &[], (250.0, 230.0)), Some(2));
        assert_eq!(hit(&items, &[], (150.0, 150.0)), None);
        let svg = svg(&[card(3, 10.0, 10.0)], &items, |_| "À faire".into());
        assert!(svg.starts_with("<svg") && svg.contains("<path") && svg.contains("Tâche 3"));
    }

    #[test]
    fn free_slot_skips_occupied_places() {
        assert_eq!(free_slot(&[]), (40.0, 40.0));
        assert_eq!(free_slot(&[card(1, 40.0, 40.0)]), (270.0, 40.0));
    }
}
