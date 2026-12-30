//! Actions des pages Clients, Projets et Paramètres.

use slint::ComponentHandle;
use taskflow_core::store::{McpPermission, PROJECT_STATUSES};
use taskflow_core::{backup, share, ClientInput, ProjectInput};

use crate::app::{with_app, App, Report};
use crate::handlers_tasks::{after_change, on, select};
use crate::{platform, refresh, Api, MainWindow};

fn bump_client(app: &App) {
    let ui = app.ui();
    let api = ui.global::<Api>();
    api.set_client_rev(api.get_client_rev() + 1);
}

fn bump_project(app: &App) {
    let ui = app.ui();
    let api = ui.global::<Api>();
    api.set_project_rev(api.get_project_rev() + 1);
}

pub fn restore_pending_path(app: &App) -> std::path::PathBuf {
    app.paths.root.join("restore.pending")
}

pub fn wire(ui: &MainWindow) {
    let api = ui.global::<Api>();

    on!(api, on_client_search, |app, text| {
        app.st.borrow_mut().client_search = text.to_string();
        refresh::clients(app);
    });
    on!(api, on_client_select, |app, idx| {
        let id = app.st.borrow().client_page_ids.get(idx.max(0) as usize).copied();
        app.st.borrow_mut().client_selected = id;
        refresh::clients(app);
        bump_client(app);
    });
    on!(api, on_client_new, |app| {
        let input = ClientInput { name: "Nouveau client".into(), ..Default::default() };
        let Some(id) = app.store().create_client(&input).report(app) else { return };
        let mut st = app.st.borrow_mut();
        st.client_selected = Some(id);
        st.client_search.clear();
        drop(st);
        refresh::lookups(app);
        refresh::clients(app);
        bump_client(app);
    });
    on!(api, on_client_save, |app, name, company, email, phone, desc| {
        let Some(id) = app.st.borrow().client_selected else { return };
        let old = app.store().get_client(id).ok();
        let input = ClientInput {
            name: name.to_string(),
            company: company.to_string(),
            email: email.to_string(),
            phone: phone.to_string(),
            description: desc.to_string(),
            notes: old.map(|c| c.notes).unwrap_or_default(),
        };
        if app.store().update_client(id, &input).report(app).is_some() {
            app.toast("Client enregistré.");
        }
        after_change(app);
    });
    on!(api, on_client_delete, |app| {
        let Some(id) = app.st.borrow().client_selected else { return };
        if app.confirm("client-delete", "Cliquez encore pour supprimer ce client (ses tâches sont conservées).") {
            app.store().delete_client(id).report(app);
            app.st.borrow_mut().client_selected = None;
            after_change(app);
            bump_client(app);
        }
    });
    on!(api, on_project_select, |app, idx| {
        let id = app.st.borrow().project_page_ids.get(idx.max(0) as usize).copied();
        app.st.borrow_mut().project_selected = id;
        refresh::projects(app);
        bump_project(app);
    });
    on!(api, on_project_new, |app| {
        let input = ProjectInput { name: "Nouveau projet".into(), status: "active".into(), color: "#6366f1".into(), ..Default::default() };
        let Some(id) = app.store().create_project(&input).report(app) else { return };
        app.st.borrow_mut().project_selected = Some(id);
        refresh::lookups(app);
        refresh::projects(app);
        bump_project(app);
    });
    on!(api, on_project_save, |app, name, desc, status| {
        let Some(id) = app.st.borrow().project_selected else { return };
        let old = app.store().get_project(id).ok();
        let input = ProjectInput {
            name: name.to_string(),
            description: desc.to_string(),
            color: old.map(|p| p.color).filter(|c| !c.is_empty()).unwrap_or_else(|| "#6366f1".into()),
            status: PROJECT_STATUSES.get(status.max(0) as usize).map(|(k, _)| k.to_string()).unwrap_or_else(|| "active".into()),
        };
        if app.store().update_project(id, &input).report(app).is_some() {
            app.toast("Projet enregistré.");
        }
        after_change(app);
    });
    on!(api, on_project_delete, |app| {
        let Some(id) = app.st.borrow().project_selected else { return };
        if app.confirm("project-delete", "Cliquez encore pour supprimer ce projet (ses tâches sont conservées).") {
            app.store().delete_project(id).report(app);
            app.st.borrow_mut().project_selected = None;
            after_change(app);
            bump_project(app);
        }
    });
    on!(api, on_open_filtered, |app, project_idx, client_idx| {
        {
            let mut st = app.st.borrow_mut();
            st.project_filter = if project_idx <= 0 { None } else { st.project_ids.get(project_idx as usize - 1).copied() };
            st.client_filter = if client_idx <= 0 { None } else { st.client_ids.get(client_idx as usize - 1).copied() };
            st.view = 2;
            st.show_done = true;
        }
        let ui = app.ui();
        let api = ui.global::<Api>();
        api.set_show_done(true);
        api.set_view(2);
        api.set_page(1);
        refresh::all(app);
    });

    on!(api, on_mcp_changed, |app, enabled, perm, destructive, log_reads| {
        let mut store = app.store();
        let mut s = store.mcp_settings();
        s.enabled = enabled;
        s.permission = if perm == 1 { McpPermission::ReadWrite } else { McpPermission::ReadOnly };
        s.allow_destructive = destructive;
        store.set_mcp_settings(&s).report(app);
        store.set_setting_bool("mcp.log_reads", log_reads).report(app);
        drop(store);
        app.toast(if enabled { "Accès de Claude Code mis à jour (effet immédiat)." } else { "Accès de Claude Code révoqué." });
        refresh::settings(app);
    });
    on!(api, on_copy_mcp_command, |app| {
        if platform::clipboard::set_text(&refresh::mcp_command()).report(app).is_some() {
            app.toast("Commande copiée : collez-la dans un terminal, une seule fois.");
        }
    });
    on!(api, on_autostart_changed, |app, on| {
        platform::autostart::set(on).report(app);
        refresh::settings(app);
    });
    on!(api, on_float_on_top_changed, |app, on| {
        app.store().set_setting_bool("float.on_top", on).report(app);
        if let Some(f) = app.float.upgrade() {
            f.set_on_top(on);
        }
    });
    on!(api, on_save_hotkeys, |app, add, float| {
        app.store().set_setting("hotkeys.quick_add", add.trim()).report(app);
        app.store().set_setting("hotkeys.floating", float.trim()).report(app);
        crate::system::register_hotkeys(app);
    });
    on!(api, on_show_float, |app| { crate::float::show(app) });
    on!(api, on_default_project_changed, |app, idx| {
        let id = if idx <= 0 { None } else { app.st.borrow().project_ids.get(idx as usize - 1).copied() };
        let value = id.map(|i| i.to_string()).unwrap_or_default();
        app.store().set_setting(crate::app::DEFAULT_PROJECT_KEY, &value).report(app);
        refresh::lookups(app);
    });
    on!(api, on_ai_configure, |app, i| {
        let Some(c) = crate::mcp_clients::CLIENTS.get(i.max(0) as usize) else { return };
        match crate::mcp_clients::configure(c) {
            Ok(p) => app.toast(format!("{} configuré ({}). Redémarrez-le pour voir iWillDoIt.", c.name, p.display())),
            Err(e) => app.error(format!("{} : {e}", c.name)),
        }
        refresh::settings(app);
    });
    on!(api, on_ai_copy, |app, i| {
        let Some(c) = crate::mcp_clients::CLIENTS.get(i.max(0) as usize) else { return };
        if platform::clipboard::set_text(&crate::mcp_clients::snippet(c)).report(app).is_some() {
            app.toast(format!("Configuration pour {} copiée.", c.name));
        }
    });
    on!(api, on_update_check, |app| { crate::updater::check(app, false) });
    on!(api, on_update_install, |app| { crate::updater::install(app) });
    on!(api, on_update_auto_changed, |app, on| {
        app.store().set_setting_bool("update.auto", on).report(app);
    });
    on!(api, on_lang_changed, |app, idx| {
        app.store().set_setting("ui.lang", &idx.to_string()).report(app);
        crate::system::apply_language(app);
        refresh::all(app);
        refresh::detail(app, false);
    });
    on!(api, on_theme_changed, |app, idx| {
        app.store().set_setting("ui.theme", &idx.to_string()).report(app);
        crate::system::apply_theme(app);
    });
    on!(api, on_backup_now, |app| {
        let r = backup::create_backup(&app.store(), None);
        if let Some(p) = r.report(app) {
            backup::rotate(&app.paths, 10).ok();
            app.toast(format!("Sauvegarde créée : {}", p.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()));
        }
        refresh::settings(app);
    });
    on!(api, on_backup_verify, |app, i| {
        let Some(p) = app.st.borrow().backups.get(i.max(0) as usize).cloned() else { return };
        match backup::verify_backup(&p) {
            Ok(_) => app.toast("Sauvegarde intacte : base et fichiers vérifiés."),
            Err(e) => app.error(format!("sauvegarde invalide : {e}")),
        }
    });
    on!(api, on_backup_restore, |app, i| {
        let Some(p) = app.st.borrow().backups.get(i.max(0) as usize).cloned() else { return };
        if !app.confirm(&format!("restore-{i}"), "Restaurer remplace les données actuelles (une sauvegarde est faite avant) : cliquez encore pour confirmer.") {
            return;
        }
        if backup::verify_backup(&p).report(app).is_none() {
            return;
        }
        if std::fs::write(restore_pending_path(app), p.display().to_string()).report(app).is_none() {
            return;
        }
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).arg("--after-restore").spawn();
        }
        slint::quit_event_loop().ok();
    });
    on!(api, on_open_data_folder, |app| {
        let _ = std::process::Command::new("explorer.exe").arg(&app.paths.root).spawn();
    });
    on!(api, on_import_task, |app| {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Importer une tâche iWillDoIt")
            .add_filter("Tâche iWillDoIt", &["zip", "json"])
            .pick_file()
        else {
            return;
        };
        let is_zip = path.extension().map(|e| e.eq_ignore_ascii_case("zip")).unwrap_or(false);
        let result = if is_zip {
            share::import_task_zip(&mut app.store(), &path, share::ImportMode::CreateCopy).map(|r| r.task_id)
        } else {
            std::fs::read_to_string(&path)
                .map_err(taskflow_core::Error::from)
                .and_then(|s| serde_json::from_str::<share::SharedTask>(&s).map_err(taskflow_core::Error::from))
                .and_then(|t| {
                    let mut report = share::ImportReport { task_id: 0, already_existed: false, warnings: Vec::new() };
                    share::import_shared(&mut app.store(), &t, &mut report)
                })
        };
        if let Some(id) = result.report(app) {
            app.toast("Tâche importée.");
            let ui = app.ui();
            ui.global::<Api>().set_page(1);
            after_change(app);
            select(app, id);
        }
    });
    on!(api, on_empty_trash, |app| {
        if app.confirm("empty-trash", "Vider la corbeille supprime définitivement ces tâches : cliquez encore pour confirmer.") {
            if let Some(n) = app.store().empty_trash().report(app) {
                app.toast(format!("{n} tâche(s) supprimée(s) définitivement."));
            }
            after_change(app);
        }
    });
    on!(api, on_status_add, |app, name| {
        if name.trim().is_empty() {
            return;
        }
        app.store().create_status(name.trim(), "#64748b", false).report(app);
        after_change(app);
    });
    on!(api, on_status_rename, |app, id, name| {
        let s = app.store().list_statuses().ok().and_then(|l| l.into_iter().find(|s| s.id == id as i64));
        if let Some(s) = s {
            app.store().update_status(s.id, name.trim(), &s.color, s.is_done).report(app);
            app.toast("Statut renommé.");
        }
        after_change(app);
    });
    on!(api, on_status_delete, |app, id| {
        if app.confirm(&format!("status-{id}"), "Cliquez encore pour supprimer ce statut.") {
            app.store().delete_status(id as i64).report(app);
            after_change(app);
        }
    });
    on!(api, on_template_use, |app, id| {
        let Some(tid) = app.store().create_from_template(id as i64, None).report(app) else { return };
        app.ui().global::<Api>().set_page(1);
        after_change(app);
        select(app, tid);
    });
    on!(api, on_template_delete, |app, id| {
        app.store().delete_template(id as i64).report(app);
        refresh::settings(app);
    });
}
