//! Fenêtre flottante toujours au premier plan et mode concentration.

use slint::ComponentHandle;
use taskflow_core::{time, Sort, TaskQuery, View};

use crate::app::{with_app, App, Report};
use crate::convert::model;
use crate::{handlers_tasks, refresh, FloatWindow, StepRow};

pub fn show(app: &App) {
    let Some(f) = app.float.upgrade() else { return };
    f.show().report(app);
    refresh(app);
    crate::system::raise(f.window());
}

pub fn toggle(app: &App) {
    let Some(f) = app.float.upgrade() else { return };
    if f.window().is_visible() {
        f.hide().ok();
    } else {
        show(app);
    }
}

pub fn focus(app: &App, id: Option<i64>) {
    app.st.borrow_mut().focus = id;
    show(app);
}

/// Réunion des vues cochées (bits : 1 aujourd'hui, 2 urgentes, 4 toutes, 8 à venir), sans doublon.
fn union_of_views(app: &App, mask: i32) -> Vec<taskflow_core::TaskSummary> {
    let views = [(1, View::Today, Sort::Smart), (2, View::Urgent, Sort::Smart), (4, View::All, Sort::Smart), (8, View::Upcoming, Sort::Due)];
    let store = app.store();
    let mut out: Vec<taskflow_core::TaskSummary> = Vec::new();
    for (bit, view, sort) in views {
        if mask & bit == 0 {
            continue;
        }
        for t in store.list_tasks(&TaskQuery { view, sort, limit: Some(300), ..Default::default() }).unwrap_or_default() {
            if !out.iter().any(|x| x.id == t.id) {
                out.push(t);
            }
        }
    }
    out
}

pub fn refresh(app: &App) {
    let Some(f) = app.float.upgrade() else { return };
    if !f.window().is_visible() && app.st.borrow().focus.is_none() {
        return;
    }
    let mask = app.st.borrow().float_view;
    f.set_v_today(mask & 1 != 0);
    f.set_v_urgent(mask & 2 != 0);
    f.set_v_all(mask & 4 != 0);
    f.set_v_upcoming(mask & 8 != 0);
    let list = union_of_views(app, mask);
    f.set_tasks(refresh::tree(app, &list));
    let store = app.store();
    let focus = app.st.borrow().focus;
    let detail = focus.and_then(|id| store.task_detail(id).ok());
    let elapsed = focus.and_then(|id| store.elapsed_secs(id).ok()).unwrap_or(0);
    drop(store);
    match detail {
        Some(d) if d.task.deleted_at.is_none() => {
            f.set_focus_id(d.task.id as i32);
            f.set_focus_title(d.task.title.clone().into());
            f.set_focus_time(format!("Temps : {}", time::format_duration(elapsed)).into());
            f.set_focus_timer(d.task.timer_started_at.is_some());
            f.set_focus_progress(
                if d.steps_total > 0 { format!("{}/{} étapes", d.steps_done, d.steps_total) } else { String::new() }.into(),
            );
            f.set_focus_steps(model(
                d.steps.iter().map(|s| StepRow { id: s.id as i32, title: s.title.clone().into(), done: s.done }).collect(),
            ));
        }
        _ => {
            app.st.borrow_mut().focus = None;
            f.set_focus_id(-1);
        }
    }
}

pub fn wire(f: &FloatWindow) {
    f.on_quick_add(|text| {
        with_app(|app| {
            let title = text.trim().to_string();
            if title.is_empty() {
                return;
            }
            let project = app.default_project();
            let mut store = app.store();
            if let Some(id) = store.quick_add(&title).report(app) {
                let today = time::today_str();
                let p = taskflow_core::TaskPatch { due_date: Some(Some(today)), project_id: project.map(Some), ..Default::default() };
                store.update_task(id, &p).ok();
                store.apply_default_reminders(id).ok();
            }
            drop(store);
            refresh::all(app);
        })
    });
    f.on_open(|id| {
        with_app(|app| {
            crate::system::show_main(app);
            handlers_tasks::select(app, id as i64);
        })
    });
    f.on_toggle(|id| with_app(|app| handlers_tasks::toggle_done(app, id as i64)));
    f.on_focus_on(|id| with_app(|app| focus(app, Some(id as i64))));
    f.on_unfocus(|| with_app(|app| focus(app, None)));
    f.on_focus_timer_toggle(|| {
        with_app(|app| {
            let Some(id) = app.st.borrow().focus else { return };
            let running = app.store().get_task(id).map(|t| t.timer_started_at.is_some()).unwrap_or(false);
            if running {
                app.store().stop_timer(id).report(app);
            } else {
                app.store().start_timer(id).report(app);
            }
            refresh::all(app);
        })
    });
    f.on_focus_step(|sid| {
        with_app(|app| {
            let done = app.store().get_step(sid as i64).map(|s| s.done).unwrap_or(false);
            app.store().set_step_done(sid as i64, !done).report(app);
            refresh::all(app);
        })
    });
    f.on_focus_done(|| {
        with_app(|app| {
            let Some(id) = app.st.borrow().focus else { return };
            let running = app.store().get_task(id).map(|t| t.timer_started_at.is_some()).unwrap_or(false);
            if running {
                app.store().stop_timer(id).ok();
            }
            let done = app.store().done_status().ok();
            if let Some(sid) = done {
                app.store().set_status(id, sid).report(app);
            }
            app.st.borrow_mut().focus = None;
            refresh::all(app);
        })
    });
    f.on_open_main(|| with_app(crate::system::show_main_rc));
    f.on_toggle_view(|bit| {
        with_app(|app| {
            let mut mask = app.st.borrow().float_view ^ (1 << bit);
            if mask == 0 {
                mask = 1 << bit;
            }
            app.st.borrow_mut().float_view = mask;
            app.store().set_setting("float.views", &mask.to_string()).ok();
            refresh(app);
        })
    });
    f.on_expand(|id| with_app(|app| handlers_tasks::toggle_expand(app, id as i64)));
}
