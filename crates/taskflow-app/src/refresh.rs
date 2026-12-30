//! Recharge les données affichées depuis le cœur.

use slint::{ComponentHandle, Image, SharedString};
use taskflow_core::store::{POSTIT_COLORS, PROJECT_STATUSES};
use taskflow_core::{backup, time, Priority, Sort, TaskQuery, View};

use crate::app::{App, Report};
use crate::i18n::tr;
use crate::convert::{color, model, size_text, strings, task_row, history_text};
use crate::{Api, CardRow, Chip, ClientRow, Column, Detail, FileRow, LineRow, NoteRow, ProjectRow, Stat, StepRow};

pub const VIEW_TITLES: [&str; 6] = ["Aujourd'hui", "À venir", "Toutes les tâches", "Urgentes", "Archivées", "Corbeille"];

pub fn view_of(i: i32) -> View {
    match i {
        0 => View::Today,
        1 => View::Upcoming,
        3 => View::Urgent,
        4 => View::Archived,
        5 => View::Trash,
        _ => View::All,
    }
}

fn sort_of(i: i32) -> Sort {
    match i {
        1 => Sort::Due,
        2 => Sort::Priority,
        3 => Sort::Status,
        4 => Sort::Created,
        5 => Sort::Updated,
        6 => Sort::Title,
        _ => Sort::Smart,
    }
}

pub fn current_query(app: &App) -> TaskQuery {
    let st = app.st.borrow();
    TaskQuery {
        view: view_of(st.view),
        search: (!st.search.trim().is_empty()).then(|| st.search.clone()),
        project_id: st.project_filter,
        client_id: st.client_filter,
        include_done: st.show_done,
        sort: sort_of(st.sort),
        descending: matches!(st.sort, 4 | 5),
        limit: Some(2000),
        ..Default::default()
    }
}

/// Tout ce qui dépend des données : listes de choix, page courante, fiche, fenêtre flottante.
pub fn all(app: &App) {
    lookups(app);
    let page = app.ui().global::<Api>().get_page();
    match page {
        0 => dashboard(app),
        1 => tasks(app),
        2 => clients(app),
        3 => projects(app),
        _ => settings(app),
    }
    detail(app, false);
    crate::float::refresh(app);
    app.st.borrow_mut().data_version = app.store().data_version();
}

pub fn lookups(app: &App) {
    let ui = app.ui();
    let api = ui.global::<Api>();
    let store = app.store();
    let statuses = store.list_statuses().report(app).unwrap_or_default();
    let projects = store.list_projects(false).report(app).unwrap_or_default();
    let clients = store.list_clients(None).report(app).unwrap_or_default();
    let trash = store.count_tasks(&TaskQuery { view: View::Trash, include_done: true, ..Default::default() }).unwrap_or(0);
    let default_project = store.setting_or(crate::app::DEFAULT_PROJECT_KEY, "").trim().parse::<i64>().ok();
    drop(store);
    let default_index = default_project.and_then(|id| projects.iter().position(|p| p.id == id)).map(|i| i + 1).unwrap_or(0);
    api.set_default_project_index(default_index as i32);
    api.set_status_names(strings(statuses.iter().map(|s| s.name.clone())));
    api.set_statuses(model(statuses.iter().map(|s| Chip { id: s.id as i32, name: s.name.clone().into() }).collect()));
    api.set_project_names(strings(std::iter::once(tr("Tous les projets")).chain(projects.iter().map(|p| p.name.clone()))));
    api.set_project_choices(strings(std::iter::once(tr("Aucun projet")).chain(projects.iter().map(|p| p.name.clone()))));
    api.set_client_names(strings(std::iter::once(tr("Tous les clients")).chain(clients.iter().map(|c| c.name.clone()))));
    api.set_client_choices(strings(std::iter::once(tr("Ajouter un client…")).chain(clients.iter().map(|c| c.name.clone()))));
    api.set_trash_count(trash as i32);
    let mut st = app.st.borrow_mut();
    st.status_ids = statuses.iter().map(|s| s.id).collect();
    st.project_ids = projects.iter().map(|p| p.id).collect();
    st.client_ids = clients.iter().map(|c| c.id).collect();
    let pf = st.project_filter.and_then(|id| st.project_ids.iter().position(|x| *x == id)).map(|i| i + 1).unwrap_or(0);
    let cf = st.client_filter.and_then(|id| st.client_ids.iter().position(|x| *x == id)).map(|i| i + 1).unwrap_or(0);
    if pf == 0 {
        st.project_filter = None;
    }
    if cf == 0 {
        st.client_filter = None;
    }
    api.set_project_filter(pf as i32);
    api.set_client_filter(cf as i32);
}

pub fn tasks(app: &App) {
    let ui = app.ui();
    let api = ui.global::<Api>();
    let (view, mode) = {
        let st = app.st.borrow();
        (st.view, st.mode)
    };
    api.set_title_of_view(tr(VIEW_TITLES[view.clamp(0, 5) as usize]).into());
    let q = current_query(app);
    match mode {
        1 => kanban(app, &q),
        2 => board(app),
        _ => {
            let list = app.store().list_tasks(&q).report(app).unwrap_or_default();
            api.set_task_count(list.len() as i32);
            api.set_tasks(tree(app, &list));
        }
    }
}

fn kanban(app: &App, q: &TaskQuery) {
    let ui = app.ui();
    let api = ui.global::<Api>();
    let store = app.store();
    let statuses = store.list_statuses().report(app).unwrap_or_default();
    let mut q = q.clone();
    q.sort = Sort::Kanban;
    q.include_done = true;
    if q.view == View::All {
        q.include_done = true;
    }
    let list = store.list_tasks(&q).report(app).unwrap_or_default();
    drop(store);
    let show_archived = q.view == View::Archived;
    let cols: Vec<Column> = statuses
        .iter()
        .filter(|s| show_archived || !s.is_archived)
        .map(|s| {
            let tasks: Vec<_> = list.iter().filter(|t| t.status_id == s.id).collect();
            Column {
                id: s.id as i32,
                name: s.name.clone().into(),
                color: color(&s.color),
                count: tasks.len() as i32,
                tasks: model(tasks.into_iter().map(task_row).collect()),
            }
        })
        .collect();
    app.st.borrow_mut().status_ids = statuses.iter().filter(|s| show_archived || !s.is_archived).map(|s| s.id).collect();
    api.set_task_count(list.len() as i32);
    api.set_kanban_rows(cols.iter().map(|c| c.count).max().unwrap_or(0));
    api.set_columns(model(cols));
}

/// Sous-titre d'un post-it : statut, étapes, sous-tâches, pièces jointes.
pub fn card_subtitle(c: &taskflow_core::BoardCard) -> String {
    let mut parts = vec![c.status.clone()];
    if c.steps_total > 0 {
        parts.push(format!("{}{}/{}", tr("Étapes "), c.steps_done, c.steps_total));
    }
    if c.subtasks_total > 0 {
        parts.push(format!("{}{}/{}", tr("Sous-tâches "), c.subtasks_done, c.subtasks_total));
    }
    if c.attachment_count > 0 {
        parts.push(format!("{}{}", tr("PJ "), c.attachment_count));
    }
    parts.join(" · ")
}

/// Tableau courant (le premier si aucun n'est choisi ou s'il a disparu).
pub fn current_board(app: &App) -> Option<i64> {
    let mut store = app.store();
    let boards = store.list_boards().report(app)?;
    let wanted = app.st.borrow().board_id;
    let id = match boards.iter().find(|b| b.id == wanted) {
        Some(b) => b.id,
        None => store.first_board().report(app)?,
    };
    drop(store);
    app.st.borrow_mut().board_id = id;
    Some(id)
}

pub fn board(app: &App) {
    let ui = app.ui();
    let api = ui.global::<Api>();
    let Some(id) = current_board(app) else { return };
    let store = app.store();
    let boards = store.list_boards().unwrap_or_default();
    let cards = store.board_cards(id).report(app).unwrap_or_default();
    let items = store.board_items(id).report(app).unwrap_or_default();
    drop(store);
    let link_start = app.st.borrow().link_start;
    let today = time::today_str();
    api.set_board_names(strings(boards.iter().map(|b| b.name.clone())));
    api.set_board_index(boards.iter().position(|b| b.id == id).unwrap_or(0) as i32);
    api.set_board_linking(link_start.is_some());
    api.set_task_count(cards.len() as i32);
    api.set_board_items(model(crate::board_render::item_rows(&items, &cards)));
    api.set_cards(model(
        cards
            .iter()
            .map(|c| CardRow {
                id: c.task_id as i32,
                title: c.title.clone().into(),
                sub: card_subtitle(c).into(),
                x: c.x as f32,
                y: c.y as f32,
                w: c.w as f32,
                h: c.h as f32,
                color: color(if c.color.is_empty() { POSTIT_COLORS[0] } else { &c.color }),
                done: c.is_done,
                priority: c.priority.as_i64() as i32,
                prio_label: crate::convert::prio_label(c.priority).into(),
                due: crate::convert::due_text(c.due_date.as_deref(), None).into(),
                overdue: !c.is_done && c.due_date.as_deref().is_some_and(|d| d < today.as_str()),
                files: c.attachment_count as i32,
                subs: if c.subtasks_total > 0 { format!("{}/{}", c.subtasks_done, c.subtasks_total) } else { String::new() }
                    .into(),
                steps: if c.steps_total > 0 { format!("{}/{}", c.steps_done, c.steps_total) } else { String::new() }.into(),
                tags: c.tags.iter().map(|t| format!("#{t}")).collect::<Vec<_>>().join(" ").into(),
                link_start: link_start == Some(c.task_id),
            })
            .collect(),
    ));
}

pub fn dashboard(app: &App) {
    let ui = app.ui();
    let api = ui.global::<Api>();
    let Some(d) = app.store().dashboard().report(app) else { return };
    let stat = |label: &str, value: i64, c: &str| Stat { label: tr(label).into(), value: value as i32, color: color(c) };
    api.set_stats(model(vec![
        stat("Tâches ouvertes", d.open_tasks, "#4f46e5"),
        stat("À faire aujourd'hui", d.due_today, "#0891b2"),
        stat("En retard", d.overdue, "#dc2626"),
        stat("Urgentes", d.urgent, "#ea580c"),
        stat("En cours", d.in_progress, "#7c3aed"),
        stat("Terminées (7 j)", d.done_last_7_days, "#16a34a"),
    ]));
    api.set_urgent_tasks(tree(app, &d.top_urgent));
    api.set_soon_tasks(tree(app, &d.due_soon));
    let recent = app
        .store()
        .list_tasks(&TaskQuery { include_done: true, sort: Sort::Updated, descending: true, limit: Some(10), ..Default::default() })
        .unwrap_or_default();
    api.set_recent_tasks(tree(app, &recent));
}

/// Lignes d'une liste avec les sous-tâches dépliées.
pub fn tree(app: &App, list: &[taskflow_core::TaskSummary]) -> slint::ModelRc<crate::TaskRow> {
    let expanded = app.st.borrow().expanded.clone();
    crate::convert::tree_rows(&app.store(), list, &expanded)
}

pub fn clients(app: &App) {
    let ui = app.ui();
    let api = ui.global::<Api>();
    let search = app.st.borrow().client_search.clone();
    let list = app.store().list_clients((!search.is_empty()).then_some(search.as_str())).report(app).unwrap_or_default();
    let selected = app.st.borrow().client_selected;
    let idx = selected.and_then(|id| list.iter().position(|c| c.id == id));
    api.set_clients(model(
        list.iter()
            .map(|c| ClientRow {
                id: c.id as i32,
                name: c.name.clone().into(),
                company: c.company.clone().into(),
                email: c.email.clone().into(),
                phone: c.phone.clone().into(),
                description: c.description.clone().into(),
                open: c.open_count as i32,
                total: c.task_count as i32,
            })
            .collect(),
    ));
    app.st.borrow_mut().client_page_ids = list.iter().map(|c| c.id).collect();
    api.set_client_selected(idx.map(|i| i as i32).unwrap_or(-1));
    let tasks = match selected {
        Some(id) if idx.is_some() => app
            .store()
            .list_tasks(&TaskQuery { client_id: Some(id), include_done: true, ..Default::default() })
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    api.set_client_tasks(tree(app, &tasks));
}

pub fn projects(app: &App) {
    let ui = app.ui();
    let api = ui.global::<Api>();
    let list = app.store().list_projects(true).report(app).unwrap_or_default();
    let selected = app.st.borrow().project_selected;
    let idx = selected.and_then(|id| list.iter().position(|p| p.id == id));
    api.set_projects(model(
        list.iter()
            .map(|p| ProjectRow {
                id: p.id as i32,
                name: p.name.clone().into(),
                description: p.description.clone().into(),
                color: color(&p.color),
                status_index: PROJECT_STATUSES.iter().position(|(k, _)| *k == p.status).unwrap_or(0) as i32,
                open: p.open_count as i32,
                total: p.task_count as i32,
            })
            .collect(),
    ));
    app.st.borrow_mut().project_page_ids = list.iter().map(|p| p.id).collect();
    api.set_project_selected(idx.map(|i| i as i32).unwrap_or(-1));
    let tasks = match selected {
        Some(id) if idx.is_some() => app
            .store()
            .list_tasks(&TaskQuery { project_id: Some(id), include_done: true, ..Default::default() })
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    api.set_project_tasks(tree(app, &tasks));
}

pub fn settings(app: &App) {
    let ui = app.ui();
    let api = ui.global::<Api>();
    let store = app.store();
    let mcp = store.mcp_settings();
    api.set_mcp_enabled(mcp.enabled);
    api.set_mcp_permission(if mcp.permission == taskflow_core::store::McpPermission::ReadWrite { 1 } else { 0 });
    api.set_mcp_destructive(mcp.allow_destructive);
    api.set_mcp_log_reads(store.setting_bool("mcp.log_reads", false));
    api.set_mcp_last_seen(
        match (&mcp.last_seen, &mcp.client_name) {
            (Some(at), Some(name)) => tr(&format!("Dernière connexion : {name}, {}", time::display_ts(at))),
            (Some(at), None) => tr(&format!("Dernière connexion : {}", time::display_ts(at))),
            _ => tr("Aucun assistant IA ne s'est encore connecté."),
        }
        .into(),
    );
    let history = store.history_by_origin("claude", 40).unwrap_or_default();
    api.set_ai_history(model(
        history
            .iter()
            .map(|h| LineRow {
                id: h.id as i32,
                when: time::display_ts(&h.at).into(),
                text: format!(
                    "{} — {}{}",
                    h.tool.clone().unwrap_or_else(|| h.action.clone()),
                    h.task_title.clone().map(|t| format!("« {t} » ")).unwrap_or_default(),
                    h.result.clone().unwrap_or_default()
                )
                .into(),
                claude: true,
            })
            .collect(),
    ));
    api.set_hotkey_add(store.setting_or("hotkeys.quick_add", crate::platform::hotkeys::DEFAULT_QUICK_ADD).into());
    api.set_hotkey_float(store.setting_or("hotkeys.floating", crate::platform::hotkeys::DEFAULT_TOGGLE_FLOATING).into());
    api.set_float_on_top(store.setting_bool("float.on_top", true));
    let templates = store.list_templates().unwrap_or_default();
    drop(store);
    api.set_templates(model(templates.iter().map(|t| Chip { id: t.id as i32, name: t.name.clone().into() }).collect()));
    api.set_mcp_command(mcp_command().into());
    api.set_app_version(taskflow_core::APP_VERSION.into());
    api.set_update_auto(crate::updater::auto_enabled(app));
    api.set_changelog(
        crate::updater::CHANGELOG
            .trim_start_matches("# Journal des versions")
            .trim()
            .replace("**", "")
            .replace("## ", "Version ")
            .into(),
    );
    api.set_ai_clients(model(
        crate::mcp_clients::CLIENTS
            .iter()
            .map(|c| crate::AiClient {
                name: c.name.into(),
                path: crate::mcp_clients::config_path(c).map(|p| p.display().to_string()).unwrap_or_default().into(),
                configured: crate::mcp_clients::is_configured(c),
            })
            .collect(),
    ));
    api.set_autostart(crate::platform::autostart::is_enabled());
    api.set_data_folder(app.paths.root.display().to_string().into());
    let backups = backup::list_backups(&app.paths).unwrap_or_default();
    api.set_backup_info(
        tr(&match backup::last_backup_age_hours(&app.paths) {
            Some(h) if h < 1 => "Dernière sauvegarde complète : il y a moins d'une heure. Chaque jour une complète (10 gardées) et, dans la journée, la base toutes les 30 min si elle change (12 gardées).".to_string(),
            Some(h) => format!("Dernière sauvegarde complète : il y a {h} h. Chaque jour une complète (10 gardées) et, dans la journée, la base toutes les 30 min si elle change (12 gardées)."),
            None => "Aucune sauvegarde pour l'instant.".to_string(),
        })
        .into(),
    );
    api.set_backups(model(
        backups
            .iter()
            .enumerate()
            .map(|(i, b)| LineRow {
                id: i as i32,
                when: b.modified.clone().into(),
                text: format!("{} ({})", b.file_name, size_text(b.size as i64)).into(),
                claude: false,
            })
            .collect(),
    ));
    app.st.borrow_mut().backups = backups.into_iter().map(|b| b.path).collect();
}

pub fn mcp_command() -> String {
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("iwilldoit-mcp.exe")))
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "iwilldoit-mcp.exe".into());
    format!("claude mcp add --scope user iwilldoit -- \"{exe}\"")
}

/// Recharge la fiche ouverte. `reset` remplace aussi le texte des champs en cours d'édition.
pub fn detail(app: &App, reset: bool) {
    let ui = app.ui();
    let api = ui.global::<Api>();
    let Some(id) = app.selected() else {
        api.set_has_detail(false);
        return;
    };
    let store = app.store();
    let d = match store.task_detail(id) {
        Ok(d) => d,
        Err(_) => {
            drop(store);
            app.st.borrow_mut().selected = None;
            api.set_has_detail(false);
            return;
        }
    };
    let history = store.task_history(id).unwrap_or_default();
    let elapsed = store.elapsed_secs(id).unwrap_or(0);
    let statuses = store.list_statuses().unwrap_or_default();
    let thumbs: Vec<Option<std::path::PathBuf>> =
        d.attachments.iter().map(|a| if a.is_image { store.attachment_thumbnail(a.id).ok() } else { None }).collect();
    let missing: Vec<bool> = d.attachments.iter().map(|a| store.attachment_path(a.id).is_err()).collect();
    drop(store);
    let st = app.st.borrow();
    let t = &d.task;
    let status_index = t.status.as_ref().and_then(|s| statuses.iter().position(|x| x.id == s.id)).unwrap_or(0);
    let project_index = t.project_id.and_then(|p| st.project_ids.iter().position(|x| *x == p)).map(|i| i + 1).unwrap_or(0);
    drop(st);
    let detail = Detail {
        id: id as i32,
        title: t.title.clone().into(),
        description: t.description.clone().into(),
        status_index: status_index as i32,
        priority_index: t.priority.as_i64() as i32,
        project_index: project_index as i32,
        due: t.due_date.as_deref().map(time::display_date).unwrap_or_default().into(),
        start_time: t.start_time.clone().unwrap_or_default().into(),
        clients: model(t.clients.iter().map(|c| Chip { id: c.id as i32, name: c.name.clone().into() }).collect()),
        tags: model(t.tags.iter().map(|c| Chip { id: c.id as i32, name: c.name.clone().into() }).collect()),
        steps: model(d.steps.iter().map(|s| StepRow { id: s.id as i32, title: s.title.clone().into(), done: s.done }).collect()),
        notes: model(
            d.notes
                .iter()
                .map(|n| NoteRow {
                    id: n.id as i32,
                    content: n.content.clone().into(),
                    when: time::display_ts(&n.created_at).into(),
                    comment: n.kind == "comment",
                })
                .collect(),
        ),
        files: model(
            d.attachments
                .iter()
                .zip(thumbs)
                .zip(missing)
                .map(|((a, thumb), missing)| FileRow {
                    id: a.id as i32,
                    name: a.file_name.clone().into(),
                    info: format!(
                        "{}{}",
                        size_text(a.size),
                        if missing { " · fichier manquant" } else { "" }
                    )
                    .into(),
                    is_image: a.is_image && thumb.is_some(),
                    thumb: thumb.and_then(|p| Image::load_from_path(&p).ok()).unwrap_or_default(),
                    missing,
                })
                .collect(),
        ),
        history: model(
            history
                .iter()
                .map(|h| LineRow {
                    id: h.id as i32,
                    when: time::display_ts(&h.at).into(),
                    text: history_text(
                        &h.action,
                        h.field.as_deref(),
                        h.old_value.as_deref(),
                        h.new_value.as_deref(),
                        h.tool.as_deref(),
                    )
                    .into(),
                    claude: h.origin == "claude",
                })
                .collect(),
        ),
        reminders: model(
            d.reminders
                .iter()
                .map(|r| LineRow {
                    id: r.id as i32,
                    when: SharedString::default(),
                    text: reminder_text(r, t.due_date.as_deref()).into(),
                    claude: false,
                })
                .collect(),
        ),
        subtasks: tree(app, &d.subtasks),
        progress: if d.steps_total > 0 { d.steps_done as f32 / d.steps_total as f32 } else { 0.0 },
        progress_text: if d.steps_total > 0 {
            format!("{}/{} · {} %", d.steps_done, d.steps_total, d.steps_done * 100 / d.steps_total)
        } else {
            String::new()
        }
        .into(),
        time_text: time::format_duration(elapsed).into(),
        timer: t.timer_started_at.is_some(),
        created: time::display_ts(&t.created_at).into(),
        deleted: t.deleted_at.is_some(),
        done: t.status.as_ref().map(|s| s.is_done).unwrap_or(false),
    };
    api.set_detail(detail);
    api.set_has_detail(true);
    if reset {
        api.set_detail_rev(api.get_detail_rev() + 1);
    }
}

fn reminder_text(r: &taskflow_core::Reminder, due: Option<&str>) -> String {
    use taskflow_core::ReminderKind::*;
    let fired = if r.fired_at.is_some() { " (envoyé)" } else { "" };
    let s = match r.kind {
        At => format!("Le {}", r.remind_at.as_deref().map(time::display_ts).unwrap_or_default()),
        OnDue => "À l'échéance".to_string(),
        BeforeDue => format!("{} min avant l'échéance", r.offset_minutes),
        Overdue => "Si en retard (le lendemain à 9 h)".to_string(),
    };
    if due.is_none() && r.kind != At {
        format!("{s} — pas d'échéance{fired}")
    } else {
        format!("{s}{fired}")
    }
}

pub fn priority_of(i: i32) -> Priority {
    Priority::from_i64(i as i64)
}
