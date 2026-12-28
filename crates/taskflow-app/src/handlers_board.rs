//! Tableau blanc : choix du tableau, dessin, liens entre tâches, gomme, export.

use slint::{ComponentHandle, Model};
use taskflow_core::store::{format_points, parse_points};
use taskflow_core::BoardItem;

use crate::app::{with_app, App, Report};
use crate::board_render;
use crate::handlers_tasks::on;
use crate::{refresh, Api, MainWindow};

fn hex(c: slint::Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c.red(), c.green(), c.blue())
}

/// Couleur et épaisseur choisies dans la barre d'outils.
fn pen(app: &App) -> (String, f64) {
    let ui = app.ui();
    let api = ui.global::<Api>();
    let color = api.get_board_colors().row_data(api.get_board_color_index().max(0) as usize).unwrap_or_default();
    let width = api.get_board_widths().row_data(api.get_board_width_index().max(0) as usize).unwrap_or(4.0);
    (hex(color), width as f64)
}

fn add(app: &App, item: BoardItem) {
    let Some(b) = refresh::current_board(app) else { return };
    app.store().add_board_item(&BoardItem { board_id: b, ..item }).report(app);
    refresh::board(app);
}

/// Retire les points trop proches pour alléger les traits.
fn simplify(pts: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::with_capacity(pts.len());
    for p in pts {
        match out.last() {
            Some(l) if (l.0 - p.0).abs() + (l.1 - p.1).abs() < 2.0 => {}
            _ => out.push(p),
        }
    }
    if out.len() == 1 {
        let p = out[0];
        out.push((p.0 + 0.5, p.1 + 0.5));
    }
    out
}

fn click(app: &App, x: f64, y: f64) {
    let ui = app.ui();
    let api = ui.global::<Api>();
    let Some(b) = refresh::current_board(app) else { return };
    match api.get_board_tool() {
        6 => {
            let text = api.get_board_text().to_string();
            if text.trim().is_empty() {
                app.toast("Écrivez d'abord le texte dans la barre d'outils.");
                return;
            }
            let (color, width) = pen(app);
            add(app, BoardItem { kind: "text".into(), x1: x, y1: y, x2: x, y2: y, color, width, text, ..Default::default() });
            api.set_board_text("".into());
        }
        7 => {
            let cards = app.store().board_cards(b).unwrap_or_default();
            let Some(task) = board_render::card_at(&cards, (x, y)) else {
                app.toast("Cliquez sur un post-it.");
                return;
            };
            let start = app.st.borrow().link_start;
            match start {
                None => app.st.borrow_mut().link_start = Some(task),
                Some(from) if from == task => app.st.borrow_mut().link_start = None,
                Some(from) => {
                    app.st.borrow_mut().link_start = None;
                    let (color, width) = pen(app);
                    add(app, BoardItem { kind: "link".into(), from_task: Some(from), to_task: Some(task), color, width, ..Default::default() });
                    app.toast("Tâches reliées.");
                }
            }
            refresh::board(app);
        }
        8 => {
            let store = app.store();
            let items = store.board_items(b).unwrap_or_default();
            let cards = store.board_cards(b).unwrap_or_default();
            drop(store);
            if let Some(id) = board_render::hit(&items, &cards, (x, y)) {
                app.store().delete_board_item(id).report(app);
                refresh::board(app);
            }
        }
        _ => {}
    }
}

fn export_png(app: &App, x: f32, y: f32, w: f32, h: f32) {
    let ui = app.ui();
    let shot = match ui.window().take_snapshot() {
        Ok(s) => s,
        Err(e) => return app.error(format!("capture impossible : {e}")),
    };
    let scale = ui.window().scale_factor();
    let (sw, sh) = (shot.width(), shot.height());
    let px = |v: f32| (v * scale).round().max(0.0) as u32;
    let (x0, y0) = (px(x).min(sw), px(y).min(sh));
    let (cw, ch) = (px(w).min(sw - x0), px(h).min(sh - y0));
    if cw == 0 || ch == 0 {
        return app.error("zone du tableau introuvable");
    }
    let bytes: Vec<u8> = shot.as_bytes().to_vec();
    let Some(full) = image::RgbaImage::from_raw(sw, sh, bytes) else {
        return app.error("image illisible");
    };
    let crop = image::imageops::crop_imm(&full, x0, y0, cw, ch).to_image();
    let Some(dest) = rfd::FileDialog::new().set_file_name("tableau-blanc.png").add_filter("Image PNG", &["png"]).save_file() else {
        return;
    };
    if crop.save_with_format(&dest, image::ImageFormat::Png).report(app).is_some() {
        app.toast(format!("Image exportée (partie visible) : {}", dest.display()));
    }
}

pub fn wire(ui: &MainWindow) {
    let api = ui.global::<Api>();

    on!(api, on_board_select, |app, idx| {
        let id = app.store().list_boards().ok().and_then(|b| b.get(idx.max(0) as usize).map(|b| b.id));
        if let Some(id) = id {
            let mut st = app.st.borrow_mut();
            st.board_id = id;
            st.link_start = None;
        }
        refresh::board(app);
    });
    on!(api, on_board_new, |app| {
        let n = app.store().list_boards().map(|b| b.len()).unwrap_or(0);
        if let Some(id) = app.store().create_board(&format!("Tableau {}", n + 1)).report(app) {
            app.st.borrow_mut().board_id = id;
            app.toast("Nouveau tableau créé.");
        }
        refresh::board(app);
    });
    on!(api, on_board_delete, |app| {
        let Some(b) = refresh::current_board(app) else { return };
        if app.confirm(&format!("board-{b}"), "Supprimer ce tableau et ses dessins (les tâches restent) : cliquez encore pour confirmer.") {
            app.store().delete_board(b).report(app);
            app.st.borrow_mut().board_id = 0;
            refresh::board(app);
        }
    });
    on!(api, on_board_undo, |app| {
        let Some(b) = refresh::current_board(app) else { return };
        if app.store().undo_board_item(b).report(app).flatten().is_none() {
            app.toast("Aucun dessin à annuler.");
        }
        refresh::board(app);
    });
    on!(api, on_board_clear, |app| {
        let Some(b) = refresh::current_board(app) else { return };
        if app.confirm(&format!("clear-{b}"), "Effacer tous les dessins de ce tableau (les post-it restent) : cliquez encore pour confirmer.") {
            app.store().clear_board_items(b).report(app);
            refresh::board(app);
        }
    });
    on!(api, on_board_add_stroke, |app, pts| {
        let pts = simplify(parse_points(&pts));
        let (color, width) = pen(app);
        add(app, BoardItem { kind: "stroke".into(), points: format_points(&pts), color, width, ..Default::default() });
    });
    on!(api, on_board_add_shape, |app, tool, x1, y1, x2, y2| {
        let kind = match tool {
            2 => "rect",
            3 => "ellipse",
            4 => "line",
            _ => "arrow",
        };
        let (color, width) = pen(app);
        add(app, BoardItem { kind: kind.into(), x1: x1 as f64, y1: y1 as f64, x2: x2 as f64, y2: y2 as f64, color, width, ..Default::default() });
    });
    on!(api, on_board_click, |app, x, y| { click(app, x as f64, y as f64) });
    api.on_board_hit(|x, y| {
        let mut found = -1;
        with_app(|app| {
            let Some(b) = refresh::current_board(app) else { return };
            let store = app.store();
            let items = store.board_items(b).unwrap_or_default();
            let cards = store.board_cards(b).unwrap_or_default();
            drop(store);
            if let Some(id) = board_render::hit(&items, &cards, (x as f64, y as f64)) {
                found = id as i32;
            }
        });
        found
    });
    on!(api, on_board_item_move, |app, id, dx, dy| {
        app.store().move_board_item(id as i64, dx as f64, dy as f64).report(app);
        refresh::board(app);
    });
    on!(api, on_board_export_svg, |app| {
        let Some(b) = refresh::current_board(app) else { return };
        let store = app.store();
        let cards = store.board_cards(b).unwrap_or_default();
        let items = store.board_items(b).unwrap_or_default();
        let name = store.get_board(b).map(|x| x.name).unwrap_or_else(|_| "tableau".into());
        drop(store);
        let svg = board_render::svg(&cards, &items, refresh::card_subtitle);
        let Some(dest) = rfd::FileDialog::new().set_file_name(format!("{name}.svg")).add_filter("Image SVG", &["svg"]).save_file() else {
            return;
        };
        if std::fs::write(&dest, svg).report(app).is_some() {
            app.toast(format!("Tableau exporté : {}", dest.display()));
        }
    });
    on!(api, on_board_export_png, |app, x, y, w, h| { export_png(app, x, y, w, h) });
}
