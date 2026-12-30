//! Actions sur les tâches : navigation, listes, Kanban, tableau blanc, fiche.

use slint::ComponentHandle;
use taskflow_core::store::{LabelKind, POSTIT_COLORS};
use taskflow_core::{share, time, ReminderKind, TaskPatch};

use crate::app::{with_app, App, Report};
use crate::{platform, refresh, Api, MainWindow};

macro_rules! on {
    ($api:expr, $cb:ident, |$app:ident $(, $arg:ident)*| $body:block) => {
        $api.$cb(move |$($arg),*| with_app(|$app| $body))
    };
}
pub(crate) use on;

pub fn select(app: &App, id: i64) {
    app.st.borrow_mut().selected = Some(id);
    refresh::detail(app, true);
}

pub fn after_change(app: &App) {
    refresh::all(app);
}

pub fn toggle_expand(app: &App, id: i64) {
    {
        let mut st = app.st.borrow_mut();
        if !st.expanded.remove(&id) {
            st.expanded.insert(id);
        }
    }
    refresh::all(app);
}

pub fn toggle_done(app: &App, id: i64) {
    let mut store = app.store();
    let Some(t) = store.task_summary(id).report(app) else { return };
    let target = if t.is_done {
        store.list_statuses().ok().and_then(|s| s.into_iter().find(|s| !s.is_done && !s.is_archived).map(|s| s.id))
    } else {
        store.done_status().ok()
    };
    if let Some(sid) = target {
        store.set_status(id, sid).report(app);
    }
    drop(store);
    after_change(app);
}

fn patch(app: &App, p: TaskPatch) {
    let Some(id) = app.selected() else { return };
    app.store().update_task(id, &p).report(app);
    after_change(app);
}

fn current_labels(app: &App, kind: LabelKind) -> Vec<i64> {
    let Some(id) = app.selected() else { return Vec::new() };
    let Ok(t) = app.store().get_task(id) else { return Vec::new() };
    match kind {
        LabelKind::Tag => t.tags.iter().map(|l| l.id).collect(),
        LabelKind::Category => Vec::new(),
    }
}

fn current_clients(app: &App) -> Vec<i64> {
    let Some(id) = app.selected() else { return Vec::new() };
    app.store().get_task(id).map(|t| t.clients.iter().map(|l| l.id).collect()).unwrap_or_default()
}

pub fn attach_path(app: &App, path: &std::path::Path) {
    let Some(id) = app.selected() else {
        app.toast("Ouvrez d'abord une tâche pour y joindre le fichier.");
        return;
    };
    if app.store().add_attachment_file(id, path, None).report(app).is_some() {
        app.toast(format!("Fichier joint : {}", path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()));
    }
    after_change(app);
}

pub fn paste(app: &App) {
    let Some(id) = app.selected() else { return };
    if let Some(img) = platform::clipboard::get_image() {
        if app.store().add_clipboard_image(id, &img.rgba, img.width, img.height).report(app).is_some() {
            app.toast("Capture collée dans les pièces jointes.");
        }
        after_change(app);
        return;
    }
    let files = platform::clipboard::get_file_paths();
    if files.is_empty() {
        app.toast("Le presse-papiers ne contient ni image ni chemin de fichier.");
        return;
    }
    for f in files {
        attach_path(app, &f);
    }
}

pub fn wire(ui: &MainWindow) {
    let api = ui.global::<Api>();

    on!(api, on_navigate, |app, page| {
        app.ui().global::<Api>().set_page(page);
        refresh::all(app);
    });
    on!(api, on_set_view, |app, view| {
        app.st.borrow_mut().view = view;
        app.ui().global::<Api>().set_view(view);
        refresh::tasks(app);
    });
    on!(api, on_set_mode, |app, mode| {
        app.st.borrow_mut().mode = mode;
        app.ui().global::<Api>().set_mode(mode);
        app.store().set_setting("ui.mode", &mode.to_string()).ok();
        refresh::tasks(app);
    });
    on!(api, on_search_changed, |app, text| {
        app.st.borrow_mut().search = text.to_string();
        let ui = app.ui();
        let api = ui.global::<Api>();
        api.set_search(text.clone());
        if api.get_page() != 1 && !text.trim().is_empty() {
            api.set_page(1);
            app.st.borrow_mut().view = 2;
            api.set_view(2);
        }
        refresh::tasks(app);
    });
    on!(api, on_filters_changed, |app| {
        let ui = app.ui();
        let api = ui.global::<Api>();
        let mut st = app.st.borrow_mut();
        let pf = api.get_project_filter() as usize;
        let cf = api.get_client_filter() as usize;
        st.project_filter = if pf == 0 { None } else { st.project_ids.get(pf - 1).copied() };
        st.client_filter = if cf == 0 { None } else { st.client_ids.get(cf - 1).copied() };
        st.sort = api.get_sort_index();
        st.show_done = api.get_show_done();
        drop(st);
        refresh::tasks(app);
    });
    on!(api, on_quick_add, |app, text| {
        let title = text.trim().to_string();
        if title.is_empty() {
            return;
        }
        let (pf, cf) = {
            let st = app.st.borrow();
            (st.project_filter, st.client_filter)
        };
        let pf = pf.or_else(|| app.default_project());
        let mut store = app.store();
        let Some(id) = store.quick_add(&title).report(app) else { return };
        store.apply_default_reminders(id).ok();
        if pf.is_some() || cf.is_some() {
            let p = TaskPatch { project_id: pf.map(Some), client_ids: cf.map(|c| vec![c]), ..Default::default() };
            store.update_task(id, &p).ok();
        }
        drop(store);
        app.toast(format!("Tâche ajoutée : {title}"));
        app.st.borrow_mut().selected = Some(id);
        refresh::all(app);
        refresh::detail(app, true);
    });
    on!(api, on_select_task, |app, id| { select(app, id as i64) });
    on!(api, on_toggle_done, |app, id| { toggle_done(app, id as i64) });
    on!(api, on_close_detail, |app| {
        app.st.borrow_mut().selected = None;
        app.ui().global::<Api>().set_has_detail(false);
    });
    on!(api, on_kanban_move, |app, id, col, row| {
        let sid = app.st.borrow().status_ids.get(col.max(0) as usize).copied();
        if let Some(sid) = sid {
            app.store().move_task(id as i64, sid, row.max(0) as usize).report(app);
        }
        after_change(app);
    });
    on!(api, on_board_move, |app, id, x, y| {
        let b = app.st.borrow().board_id;
        app.store().move_card(b, id as i64, x.max(0.0) as f64, y.max(0.0) as f64).report(app);
        refresh::board(app);
    });
    on!(api, on_board_color, |app, id| {
        let b = app.st.borrow().board_id;
        let cards = app.store().board_cards(b).unwrap_or_default();
        let cur = cards.iter().find(|c| c.task_id == id as i64).map(|c| c.color.clone()).unwrap_or_default();
        let i = POSTIT_COLORS.iter().position(|c| c.eq_ignore_ascii_case(&cur)).map(|i| i + 1).unwrap_or(1);
        app.store().set_card_color(b, id as i64, POSTIT_COLORS[i % POSTIT_COLORS.len()]).report(app);
        refresh::board(app);
    });
    on!(api, on_board_remove, |app, id| {
        let b = app.st.borrow().board_id;
        app.store().remove_card(b, id as i64).report(app);
        refresh::board(app);
    });
    on!(api, on_board_add_open, |app| {
        let b = app.st.borrow().board_id;
        if let Some(n) = app.store().add_open_tasks_to_board(b).report(app) {
            app.toast(format!("{n} tâche(s) ajoutée(s) au tableau."));
        }
        refresh::board(app);
    });

    on!(api, on_save_detail, |app, title, desc, due, start| {
        let due_s = due.trim().to_string();
        let due_v = if due_s.is_empty() {
            None
        } else if let Some(d) = time::parse_user_date(&due_s) {
            Some(d)
        } else {
            app.error(format!("date non reconnue : « {due_s} » (ex. 24/12/2026, demain, +3)"));
            return;
        };
        let start_v = Some(start.trim().to_string()).filter(|s| !s.is_empty());
        patch(
            app,
            TaskPatch {
                title: Some(title.to_string()),
                description: Some(desc.to_string()),
                due_date: Some(due_v),
                start_time: Some(start_v),
                ..Default::default()
            },
        );
        refresh::detail(app, true);
        app.toast("Enregistré.");
    });
    on!(api, on_set_status, |app, idx| {
        let sid = app.store().list_statuses().ok().and_then(|s| s.get(idx.max(0) as usize).map(|s| s.id));
        if let Some(sid) = sid {
            patch(app, TaskPatch { status_id: Some(sid), ..Default::default() });
        }
    });
    on!(api, on_set_priority, |app, idx| {
        patch(app, TaskPatch { priority: Some(refresh::priority_of(idx)), ..Default::default() });
    });
    on!(api, on_set_project, |app, idx| {
        let pid = if idx <= 0 { None } else { app.st.borrow().project_ids.get(idx as usize - 1).copied() };
        patch(app, TaskPatch { project_id: Some(pid), ..Default::default() });
    });
    on!(api, on_add_client, |app, idx| {
        let Some(cid) = app.st.borrow().client_ids.get((idx as usize).saturating_sub(1)).copied() else { return };
        let mut ids = current_clients(app);
        if !ids.contains(&cid) {
            ids.push(cid);
            patch(app, TaskPatch { client_ids: Some(ids), ..Default::default() });
        }
    });
    on!(api, on_remove_client, |app, cid| {
        let ids: Vec<i64> = current_clients(app).into_iter().filter(|c| *c != cid as i64).collect();
        patch(app, TaskPatch { client_ids: Some(ids), ..Default::default() });
    });
    on!(api, on_add_tag, |app, name| {
        let name = name.trim().trim_start_matches('#').to_string();
        if name.is_empty() {
            return;
        }
        let Some(tid) = app.store().ensure_label(LabelKind::Tag, &name).report(app) else { return };
        let mut ids = current_labels(app, LabelKind::Tag);
        if !ids.contains(&tid) {
            ids.push(tid);
            patch(app, TaskPatch { tag_ids: Some(ids), ..Default::default() });
        }
    });
    on!(api, on_remove_tag, |app, tid| {
        let ids: Vec<i64> = current_labels(app, LabelKind::Tag).into_iter().filter(|t| *t != tid as i64).collect();
        patch(app, TaskPatch { tag_ids: Some(ids), ..Default::default() });
    });
    on!(api, on_add_step, |app, title| {
        let Some(id) = app.selected() else { return };
        if title.trim().is_empty() {
            return;
        }
        app.store().add_step(id, title.trim(), "", None).report(app);
        after_change(app);
    });
    on!(api, on_toggle_step, |app, sid| {
        let done = app.store().get_step(sid as i64).map(|s| s.done).unwrap_or(false);
        app.store().set_step_done(sid as i64, !done).report(app);
        after_change(app);
    });
    on!(api, on_delete_step, |app, sid| {
        app.store().delete_step(sid as i64).report(app);
        after_change(app);
    });
    on!(api, on_add_note, |app, text| {
        let Some(id) = app.selected() else { return };
        if text.trim().is_empty() {
            return;
        }
        app.store().add_note(id, "note", text.trim()).report(app);
        after_change(app);
    });
    on!(api, on_delete_note, |app, nid| {
        if app.confirm(&format!("note-{nid}"), "Cliquez encore sur × pour supprimer la note.") {
            app.store().delete_note(nid as i64).report(app);
            after_change(app);
        }
    });
    on!(api, on_add_subtask, |app, title| {
        let Some(parent) = app.selected() else { return };
        if title.trim().is_empty() {
            return;
        }
        let t = taskflow_core::NewTask { title: title.trim().to_string(), parent_id: Some(parent), ..Default::default() };
        app.store().create_task(&t).report(app);
        after_change(app);
    });
    on!(api, on_attach_file, |app| {
        if app.selected().is_none() {
            return;
        }
        if let Some(files) = rfd::FileDialog::new().set_title("Joindre des fichiers").pick_files() {
            for f in files {
                attach_path(app, &f);
            }
        }
    });
    on!(api, on_paste_clipboard, |app| { paste(app) });
    on!(api, on_open_file, |app, fid| {
        let Some(path) = app.store().attachment_path(fid as i64).report(app) else { return };
        match platform::open::open_file(&path) {
            Ok(true) => {}
            Ok(false) => app.toast("Fichier exécutable : affiché dans l'Explorateur sans être lancé."),
            Err(e) => app.error(e),
        }
    });
    on!(api, on_reveal_file, |app, fid| {
        let Some(path) = app.store().attachment_path(fid as i64).report(app) else { return };
        platform::open::reveal(&path).report(app);
    });
    on!(api, on_delete_file, |app, fid| {
        if app.confirm(&format!("file-{fid}"), "Cliquez encore sur × pour supprimer la pièce jointe.") {
            app.store().delete_attachment(fid as i64).report(app);
            after_change(app);
        }
    });
    on!(api, on_timer_toggle, |app| {
        let Some(id) = app.selected() else { return };
        let running = app.store().get_task(id).map(|t| t.timer_started_at.is_some()).unwrap_or(false);
        if running {
            app.store().stop_timer(id).report(app);
        } else {
            app.store().start_timer(id).report(app);
        }
        after_change(app);
    });
    on!(api, on_add_reminder, |app, text| {
        let Some(id) = app.selected() else { return };
        let text = text.trim().to_string();
        let (d, t) = match text.split_once(' ') {
            Some((d, t)) => (d.to_string(), t.trim().to_string()),
            None => (text.clone(), "09:00".to_string()),
        };
        let Some(date) = time::parse_user_date(&d) else {
            app.error("format attendu : JJ/MM/AAAA HH:MM (ou demain 09:00)");
            return;
        };
        app.store().add_reminder(id, ReminderKind::At, Some(&format!("{date} {t}")), 0).report(app);
        after_change(app);
    });
    on!(api, on_delete_reminder, |app, rid| {
        app.store().delete_reminder(rid as i64).report(app);
        after_change(app);
    });
    on!(api, on_trash_task, |app| {
        let Some(id) = app.selected() else { return };
        if app.store().delete_task(id).report(app).is_some() {
            app.toast("Tâche placée dans la corbeille (récupérable).");
        }
        app.st.borrow_mut().selected = None;
        after_change(app);
    });
    on!(api, on_restore_task, |app| {
        let Some(id) = app.selected() else { return };
        app.store().restore_task(id).report(app);
        after_change(app);
    });
    on!(api, on_purge_task, |app| {
        let Some(id) = app.selected() else { return };
        if app.confirm("purge", "Suppression définitive, fichiers compris : cliquez encore pour confirmer.") {
            app.store().purge_task(id).report(app);
            app.st.borrow_mut().selected = None;
            after_change(app);
        }
    });
    on!(api, on_copy_text, |app| {
        let Some(id) = app.selected() else { return };
        let Some(t) = share::shared_task(&app.store(), id).report(app) else { return };
        if platform::clipboard::set_text(&share::to_text(&t)).report(app).is_some() {
            app.toast("Texte de la tâche copié.");
        }
    });
    on!(api, on_export_zip, |app| {
        let Some(id) = app.selected() else { return };
        let name = safe_name(&app.store().get_task(id).map(|t| t.title).unwrap_or_default());
        let Some(dest) = rfd::FileDialog::new().set_file_name(format!("{name}.zip")).add_filter("ZIP", &["zip"]).save_file() else {
            return;
        };
        if share::export_task_zip(&app.store(), id, &dest).report(app).is_some() {
            app.toast(format!("Exportée : {}", dest.display()));
        }
    });
    on!(api, on_export_json, |app| {
        let Some(id) = app.selected() else { return };
        let Some(t) = share::shared_task(&app.store(), id).report(app) else { return };
        let Some(json) = share::to_json(&t).report(app) else { return };
        let Some(dest) =
            rfd::FileDialog::new().set_file_name(format!("{}.json", safe_name(&t.title))).add_filter("JSON", &["json"]).save_file()
        else {
            return;
        };
        if std::fs::write(&dest, json).report(app).is_some() {
            app.toast(format!("Exportée : {}", dest.display()));
        }
    });
    on!(api, on_save_template, |app| {
        let Some(id) = app.selected() else { return };
        let title = app.store().get_task(id).map(|t| t.title).unwrap_or_default();
        if app.store().template_from_task(id, &title).report(app).is_some() {
            app.toast(format!("Modèle « {title} » enregistré (Paramètres → Modèles)."));
        }
    });
    on!(api, on_toggle_expand, |app, id| { toggle_expand(app, id as i64) });
    on!(api, on_toggle_side, |app| {
        let ui = app.ui();
        let api = ui.global::<Api>();
        let collapsed = !api.get_side_collapsed();
        api.set_side_collapsed(collapsed);
        app.store().set_setting_bool("ui.side_collapsed", collapsed).ok();
    });
    on!(api, on_add_to_board, |app| {
        let Some(id) = app.selected() else { return };
        let Some(b) = refresh::current_board(app) else { return };
        let cards = app.store().board_cards(b).unwrap_or_default();
        if cards.iter().any(|c| c.task_id == id) {
            app.toast("Cette tâche est déjà sur le tableau blanc.");
            return;
        }
        let (x, y) = crate::board_render::free_slot(&cards);
        if app.store().add_card(b, id, x, y).report(app).is_some() {
            app.toast("Tâche ajoutée au tableau blanc.");
        }
        refresh::board(app);
    });
    on!(api, on_focus_task, |app| {
        let Some(id) = app.selected() else { return };
        crate::float::focus(app, Some(id));
    });
}

fn safe_name(s: &str) -> String {
    let n: String = s.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
    let n = n.trim().chars().take(60).collect::<String>();
    if n.is_empty() {
        "tache".into()
    } else {
        n
    }
}
