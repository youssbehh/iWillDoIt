#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod board_render;
mod convert;
mod float;
mod handlers_board;
mod handlers_pages;
mod handlers_tasks;
mod i18n;
mod mcp_clients;
mod platform;
mod refresh;
mod system;
mod updater;

use slint::ComponentHandle;
use taskflow_core::{backup, Paths, Store};

slint::include_modules!();

fn fatal(msg: &str) -> ! {
    platform::notify::show("iWillDoIt ne peut pas démarrer", msg);
    eprintln!("{msg}");
    std::thread::sleep(std::time::Duration::from_secs(3));
    std::process::exit(1);
}

/// Restauration demandée depuis les paramètres : faite avant d'ouvrir la base.
fn apply_pending_restore(paths: &Paths) -> Option<String> {
    let marker = paths.root.join("restore.pending");
    let zip = std::fs::read_to_string(&marker).ok()?;
    let _ = std::fs::remove_file(&marker);
    Some(match backup::restore_backup(paths, std::path::Path::new(zip.trim())) {
        Ok(_) => "Sauvegarde restaurée.".to_string(),
        Err(e) => format!("⚠ Restauration impossible : {e}"),
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let background = args.iter().any(|a| a == "--background");
    if args.iter().any(|a| a == "--after-restore") {
        std::thread::sleep(std::time::Duration::from_millis(800));
    }

    let Some(instance) = platform::instance::acquire() else { return };

    let paths = Paths::resolve().unwrap_or_else(|e| fatal(&format!("dossier de données introuvable : {e}")));
    let _ = paths.ensure();
    let restored = apply_pending_restore(&paths);
    let store = Store::open(paths).unwrap_or_else(|e| fatal(&format!("base de données illisible : {e}")));

    let ui = MainWindow::new().unwrap_or_else(|e| fatal(&format!("interface : {e}")));
    let float_win = FloatWindow::new().unwrap_or_else(|e| fatal(&format!("interface : {e}")));
    let app = app::App::new(store, &ui, &float_win);
    app::install(app.clone());

    {
        let st_mode = app.store().setting_i64("ui.mode", 0) as i32;
        app.st.borrow_mut().mode = st_mode;
        ui.global::<Api>().set_mode(st_mode);
        float_win.set_on_top(app.store().setting_bool("float.on_top", true));
        ui.global::<Api>().set_side_collapsed(app.store().setting_bool("ui.side_collapsed", false));
        app.st.borrow_mut().float_view = (app.store().setting_i64("float.views", 3) as i32).clamp(1, 15);
    }

    handlers_tasks::wire(&ui);
    handlers_pages::wire(&ui);
    handlers_board::wire(&ui);
    float::wire(&float_win);
    system::enable_file_drop(&ui);
    system::apply_theme(&app);
    system::apply_language(&app);
    platform::autostart::migrate_legacy();
    refresh::all(&app);
    if let Some(msg) = restored {
        app.toast(msg);
    }

    let tray = system::create_tray();
    system::register_hotkeys(&app);
    let _timers = system::start_timers();
    let update_timer = slint::Timer::default();
    if app.store().setting_bool("update.auto", false) {
        update_timer.start(slint::TimerMode::SingleShot, std::time::Duration::from_secs(15), || {
            app::with_app(|app| updater::check(app, true));
        });
    }
    if args.iter().any(|a| a == "--updated") {
        app.toast(format!("iWillDoIt est à jour : version {}.", taskflow_core::APP_VERSION));
    }

    let has_tray = tray.is_some();
    ui.window().on_close_requested(move || {
        if has_tray {
            slint::CloseRequestResponse::HideWindow
        } else {
            slint::quit_event_loop().ok();
            slint::CloseRequestResponse::HideWindow
        }
    });
    float_win.window().on_close_requested(|| {
        app::with_app(|app| app.st.borrow_mut().focus = None);
        slint::CloseRequestResponse::HideWindow
    });

    instance.listen(|| {
        let _ = slint::invoke_from_event_loop(|| app::with_app(system::show_main_rc));
    });

    if !background {
        ui.show().unwrap_or_else(|e| fatal(&format!("fenêtre : {e}")));
    }
    slint::run_event_loop_until_quit().ok();

    app::with_app(|app| {
        app.store().checkpoint().ok();
    });
    drop(tray);
}
