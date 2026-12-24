//! Intégration système : zone de notification, raccourcis globaux, rappels,
//! sauvegarde automatique, glisser-déposer et suivi des écritures externes.

use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::winit_030::{winit, EventResult, WinitWindowAccessor};
use slint::{ComponentHandle, Timer, TimerMode};
use taskflow_core::backup;

use crate::app::{with_app, App, Report};
use crate::platform::hotkeys::{self, HotkeyAction};
use crate::platform::tray::{self, Tray, TrayAction};
use crate::{float, handlers_tasks, platform, refresh, Api};

pub fn raise(w: &slint::Window) {
    w.with_winit_window(|ww: &winit::window::Window| {
        ww.set_minimized(false);
        ww.focus_window();
    });
}

pub fn show_main(app: &App) {
    let ui = app.ui();
    ui.show().report(app);
    raise(ui.window());
}

pub fn show_main_rc(app: &Rc<App>) {
    show_main(app);
}

fn quick_add(app: &App) {
    show_main(app);
    let ui = app.ui();
    let api = ui.global::<Api>();
    api.set_quick_add_rev(api.get_quick_add_rev() + 1);
}

fn on_hotkey(a: HotkeyAction) {
    let _ = slint::invoke_from_event_loop(move || {
        with_app(|app| match a {
            HotkeyAction::QuickAdd => quick_add(app),
            HotkeyAction::ToggleFloating => float::toggle(app),
        })
    });
}

pub fn register_hotkeys(app: &App) {
    app.hotkeys.borrow_mut().take();
    let store = app.store();
    let add = store.setting_or("hotkeys.quick_add", hotkeys::DEFAULT_QUICK_ADD);
    let fl = store.setting_or("hotkeys.floating", hotkeys::DEFAULT_TOGGLE_FLOATING);
    drop(store);
    match hotkeys::register(&[(HotkeyAction::QuickAdd, add.clone()), (HotkeyAction::ToggleFloating, fl.clone())], on_hotkey) {
        Ok(h) => {
            *app.hotkeys.borrow_mut() = Some(h);
        }
        Err(e) => app.error(format!("raccourcis globaux : {e}")),
    }
}

pub fn create_tray() -> Option<Tray> {
    let r = tray::create(|a: TrayAction| {
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|app| match a {
                TrayAction::Open => show_main(app),
                TrayAction::QuickAdd => quick_add(app),
                TrayAction::Floating => float::show(app),
                TrayAction::Quit => {
                    slint::quit_event_loop().ok();
                }
            })
        });
    });
    match r {
        Ok(t) => Some(t),
        Err(e) => {
            eprintln!("zone de notification indisponible : {e}");
            None
        }
    }
}

/// Fichiers glissés depuis l'Explorateur sur la fenêtre principale.
pub fn enable_file_drop(ui: &crate::MainWindow) {
    ui.window().on_winit_window_event(|_w, ev| {
        if let winit::event::WindowEvent::DroppedFile(path) = ev {
            let path = path.clone();
            with_app(|app| handlers_tasks::attach_path(app, &path));
        }
        EventResult::Propagate
    });
}

fn check_reminders(app: &App) {
    let due = app.store().due_reminders(chrono::Utc::now()).unwrap_or_default();
    for r in due {
        let when = r.due_date.as_deref().map(|d| format!(" — échéance {}", taskflow_core::time::display_date(d))).unwrap_or_default();
        let title = if r.priority.is_urgent() { "TaskFlow — rappel urgent" } else { "TaskFlow — rappel" };
        platform::notify::show(title, &format!("{}{when}", r.title));
        app.store().mark_reminder_fired(r.reminder_id).ok();
    }
}

fn auto_backup(app: &App) {
    let stale = backup::last_backup_age_hours(&app.paths).map(|h| h >= 24).unwrap_or(true);
    if stale {
        let created = backup::create_backup(&app.store(), None);
        if created.is_ok() {
            backup::rotate(&app.paths, 10).ok();
        }
    }
}

/// Minuteries : chronomètre affiché (1 s), écritures de Claude Code (2 s),
/// rappels (30 s), sauvegarde quotidienne (1 h).
pub fn start_timers() -> Vec<Timer> {
    let tick = Timer::default();
    let mut last_reminder = Instant::now() - Duration::from_secs(60);
    let mut last_backup = Instant::now() - Duration::from_secs(3300);
    let mut n: u64 = 0;
    tick.start(TimerMode::Repeated, Duration::from_secs(1), move || {
        n += 1;
        with_app(|app| {
            let ui = app.ui();
            let api = ui.global::<Api>();
            if api.get_has_detail() && api.get_detail().timer {
                if let Some(id) = app.selected() {
                    let secs = app.store().elapsed_secs(id).unwrap_or(0);
                    let mut d = api.get_detail();
                    d.time_text = taskflow_core::time::format_duration(secs).into();
                    api.set_detail(d);
                }
            }
            if n % 2 == 0 {
                let v = app.store().data_version();
                if v != app.st.borrow().data_version {
                    refresh::all(app);
                }
            }
            let toast_old = app.st.borrow().toast_at.map(|t| t.elapsed() > Duration::from_secs(4)).unwrap_or(false);
            if toast_old {
                api.set_toast("".into());
                app.st.borrow_mut().toast_at = None;
            }
            if last_reminder.elapsed() >= Duration::from_secs(30) {
                last_reminder = Instant::now();
                check_reminders(app);
            }
            if last_backup.elapsed() >= Duration::from_secs(3600) {
                last_backup = Instant::now();
                auto_backup(app);
            }
            if n % 5 == 0 {
                float::refresh(app);
            }
        });
    });
    vec![tick]
}
