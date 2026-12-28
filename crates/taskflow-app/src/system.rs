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
        let title = if r.priority.is_urgent() { "iWillDoIt — rappel urgent" } else { "iWillDoIt — rappel" };
        platform::notify::show(title, &format!("{}{when}", r.title));
        app.store().mark_reminder_fired(r.reminder_id).ok();
    }
}

/// Sauvegarde quotidienne complète (10 gardées) et, dans la journée, copie de la base
/// toutes les 30 minutes si elle a changé (12 gardées, effacées le lendemain).
fn auto_backup(app: &App) {
    let stale = backup::last_backup_age_hours(&app.paths).map(|h| h >= 24).unwrap_or(true);
    if stale {
        if backup::create_backup(&app.store(), None).is_ok() {
            backup::rotate(&app.paths, 10).ok();
        }
        return;
    }
    let every = app.store().setting_i64("backup.intraday_minutes", 30);
    if every <= 0 {
        return;
    }
    let since = backup::last_auto_backup_minutes(&app.paths).unwrap_or(i64::MAX / 120);
    if since >= every && backup::data_changed_within(&app.paths, since) && backup::create_intraday_backup(&app.store()).is_ok() {
        backup::rotate_intraday(&app.paths, 12).ok();
    }
}

/// Minuteries : chronomètre affiché (1 s), écritures de Claude Code (2 s),
/// rappels (30 s), sauvegardes (vérifiées chaque minute).
pub fn start_timers() -> Vec<Timer> {
    let tick = Timer::default();
    let mut last_reminder = Instant::now() - Duration::from_secs(60);
    let mut last_backup = Instant::now() - Duration::from_secs(50);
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
            if last_backup.elapsed() >= Duration::from_secs(60) {
                last_backup = Instant::now();
                auto_backup(app);
                apply_theme(app);
            }
            if n % 5 == 0 {
                float::refresh(app);
            }
        });
    });
    vec![tick]
}

/// Thème clair de Windows pour les applications (`AppsUseLightTheme`).
#[cfg(windows)]
fn system_prefers_dark() -> bool {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let key: Vec<u16> = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize".encode_utf16().chain(Some(0)).collect();
    let name: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();
    let mut value: u32 = 1;
    let mut size: u32 = 4;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut value as *mut u32 as *mut core::ffi::c_void,
            &mut size,
        )
    };
    r == 0 && value == 0
}

#[cfg(not(windows))]
fn system_prefers_dark() -> bool {
    false
}

/// Applique le thème choisi (0 comme Windows, 1 clair, 2 sombre) aux deux fenêtres.
pub fn apply_theme(app: &App) {
    let idx = app.store().setting_i64("ui.theme", 0).clamp(0, 2) as i32;
    let dark = match idx {
        1 => false,
        2 => true,
        _ => system_prefers_dark(),
    };
    let ui = app.ui();
    ui.global::<crate::Theme>().set_dark(dark);
    ui.global::<Api>().set_theme_index(idx);
    if let Some(f) = app.float.upgrade() {
        f.global::<crate::Theme>().set_dark(dark);
    }
}

/// Applique la langue choisie (0 français, 1 anglais) aux textes Slint et Rust.
pub fn apply_language(app: &App) {
    let idx = app.store().setting_i64("ui.lang", 0).clamp(0, 1) as i32;
    crate::i18n::set_english(idx == 1);
    let _ = slint::select_bundled_translation(if idx == 1 { "en" } else { "" });
    app.ui().global::<Api>().set_lang_index(idx);
}
