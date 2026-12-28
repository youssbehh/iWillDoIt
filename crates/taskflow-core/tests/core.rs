use taskflow_core::store::{LabelKind, McpPermission};
use taskflow_core::*;

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(Paths::at(dir.path())).unwrap();
    (dir, s)
}

fn png_bytes() -> Vec<u8> {
    let w = 400;
    let h = 300;
    let rgba: Vec<u8> = (0..w * h).flat_map(|i| [(i % 255) as u8, 80, 160, 255]).collect();
    storage::encode_png(&rgba, w, h).unwrap()
}

#[test]
fn create_update_and_history() {
    let (_d, mut s) = store();
    let client = s.create_client(&ClientInput { name: "ACME".into(), email: "contact@acme.fr".into(), ..Default::default() }).unwrap();
    let project = s.create_project(&ProjectInput { name: "Refonte".into(), ..Default::default() }).unwrap();
    let tag = s.ensure_label(LabelKind::Tag, "facturation").unwrap();
    let id = s
        .create_task(&NewTask {
            title: "  Préparer la facture  ".into(),
            description: "Description".into(),
            priority: Priority::High,
            due_date: Some("2030-01-15".into()),
            start_time: Some("09:30".into()),
            client_ids: vec![client],
            tag_ids: vec![tag],
            project_id: Some(project),
            ..Default::default()
        })
        .unwrap();
    let t = s.get_task(id).unwrap();
    assert_eq!(t.title, "Préparer la facture");
    assert_eq!(t.status.as_ref().unwrap().name, "À faire");
    assert_eq!(t.clients[0].name, "ACME");
    assert_eq!(t.project.as_deref(), Some("Refonte"));

    let done = s.done_status().unwrap();
    s.update_task(id, &TaskPatch { status_id: Some(done), priority: Some(Priority::Critical), due_date: Some(None), ..Default::default() })
        .unwrap();
    let t = s.get_task(id).unwrap();
    assert!(t.completed_at.is_some());
    assert_eq!(t.due_date, None);
    let h = s.task_history(id).unwrap();
    assert!(h.iter().any(|e| e.field.as_deref() == Some("status") && e.new_value.as_deref() == Some("Terminé")));
    assert!(h.iter().any(|e| e.field.as_deref() == Some("priority") && e.new_value.as_deref() == Some("Critique")));
    assert!(h.iter().any(|e| e.field.as_deref() == Some("due_date")));
    assert!(h.iter().all(|e| e.origin == "user"));
}

#[test]
fn invalid_input_is_rejected() {
    let (_d, mut s) = store();
    assert!(s.create_task(&NewTask { title: "   ".into(), ..Default::default() }).is_err());
    assert!(s.create_task(&NewTask { title: "x".into(), due_date: Some("31/02/2030".into()), ..Default::default() }).is_err());
    assert!(s.create_task(&NewTask { title: "x".into(), start_time: Some("25:00".into()), ..Default::default() }).is_err());
    assert!(s.create_task(&NewTask { title: "x".into(), project_id: Some(999), ..Default::default() }).is_err());
    assert!(s.create_client(&ClientInput { name: "A".into(), email: "pas-un-mail".into(), ..Default::default() }).is_err());
    let parent = s.quick_add("Parent").unwrap();
    let child = s.create_task(&NewTask { title: "Enfant".into(), parent_id: Some(parent), ..Default::default() }).unwrap();
    assert!(s.update_task(parent, &TaskPatch { parent_id: Some(Some(child)), ..Default::default() }).is_err());
    assert_eq!(s.count_tasks(&TaskQuery::default()).unwrap(), 1);
}

#[test]
fn views_search_and_filters() {
    let (_d, mut s) = store();
    let today = time::today_str();
    let a = s.create_task(&NewTask { title: "Appeler le comptable".into(), due_date: Some(today.clone()), ..Default::default() }).unwrap();
    let b = s.create_task(&NewTask { title: "Corriger le bug d'export".into(), priority: Priority::Urgent, ..Default::default() }).unwrap();
    let c = s.create_task(&NewTask { title: "Écrire la doc".into(), due_date: Some("2099-01-01".into()), ..Default::default() }).unwrap();
    s.add_note(c, "note", "penser au chapitre facturation").unwrap();
    let ids = |q: TaskQuery, s: &Store| s.list_tasks(&q).unwrap().into_iter().map(|t| t.id).collect::<Vec<_>>();
    assert_eq!(ids(TaskQuery { view: View::Today, ..Default::default() }, &s), vec![a]);
    assert_eq!(ids(TaskQuery { view: View::Urgent, ..Default::default() }, &s), vec![b]);
    assert_eq!(ids(TaskQuery { view: View::Upcoming, ..Default::default() }, &s), vec![c]);
    assert_eq!(ids(TaskQuery { search: Some("factur".into()), ..Default::default() }, &s), vec![c]);
    assert_eq!(ids(TaskQuery { search: Some("ecrire".into()), ..Default::default() }, &s), vec![c]);
    assert_eq!(ids(TaskQuery { search: Some("\"OR (".into()), ..Default::default() }, &s), Vec::<i64>::new());
    let sorted = ids(TaskQuery { sort: Sort::Priority, ..Default::default() }, &s);
    assert_eq!(sorted[0], b);
}

#[test]
fn trash_restore_and_purge() {
    let (_d, mut s) = store();
    let id = s.quick_add("À supprimer").unwrap();
    let att = s.add_attachment_bytes(id, "note.txt", b"bonjour", None).unwrap();
    let file = s.attachment_path(att).unwrap();
    assert!(s.purge_task(id).is_err(), "purge refusée hors corbeille");
    s.delete_task(id).unwrap();
    assert_eq!(s.count_tasks(&TaskQuery::default()).unwrap(), 0);
    assert_eq!(s.count_tasks(&TaskQuery { view: View::Trash, ..Default::default() }).unwrap(), 1);
    s.restore_task(id).unwrap();
    assert_eq!(s.count_tasks(&TaskQuery::default()).unwrap(), 1);
    s.delete_task(id).unwrap();
    assert_eq!(s.empty_trash().unwrap(), 1);
    assert!(s.get_task(id).is_err());
    assert!(!file.exists(), "fichier supprimé avec la tâche");
}

#[test]
fn attachments_thumbnails_duplicates_and_missing_files() {
    let (_d, mut s) = store();
    let id = s.quick_add("Capture").unwrap();
    let png = png_bytes();
    let a1 = s.add_attachment_bytes(id, "écran.png", &png, None).unwrap();
    let a2 = s.add_attachment_bytes(id, "copie.png", &png, None).unwrap();
    assert_eq!(a1, a2, "même contenu → pas de doublon");
    let att = s.get_attachment(a1).unwrap();
    assert!(att.is_image);
    assert_eq!((att.width, att.height), (Some(400), Some(300)));
    let thumb = s.attachment_thumbnail(a1).unwrap();
    let t = image::open(&thumb).unwrap();
    assert!(t.width() <= 320 && t.height() <= 320);
    std::fs::remove_file(&thumb).unwrap();
    assert!(s.attachment_thumbnail(a1).unwrap().exists(), "miniature régénérée");

    let d1 = s.add_attachment_bytes(id, "rapport.pdf", b"%PDF-1", None).unwrap();
    let d2 = s.add_attachment_bytes(id, "rapport.pdf", b"%PDF-2", None).unwrap();
    assert_eq!(s.get_attachment(d2).unwrap().file_name, "rapport (2).pdf");
    s.rename_attachment(d1, "facture").unwrap();
    assert_eq!(s.get_attachment(d1).unwrap().file_name, "facture.pdf");

    let shot = s.add_clipboard_image(id, &[255u8; 4 * 10 * 10], 10, 10).unwrap();
    assert!(s.get_attachment(shot).unwrap().file_name.starts_with("capture-"));

    std::fs::remove_file(s.attachment_path(d2).unwrap()).unwrap();
    assert!(s.attachment_path(d2).is_err());
    assert_eq!(s.missing_attachments().unwrap().len(), 1);
    s.delete_attachment(d1).unwrap();
    assert_eq!(s.list_attachments(id).unwrap().len(), 3);
    let h = s.task_history(id).unwrap();
    assert!(h.iter().any(|e| e.action == "attachment_delete"));
}

#[test]
fn kanban_move_and_client_page() {
    let (_d, mut s) = store();
    let client = s.create_client(&ClientInput { name: "Dupont".into(), ..Default::default() }).unwrap();
    let a = s.create_task(&NewTask { title: "A".into(), client_ids: vec![client], ..Default::default() }).unwrap();
    let b = s.create_task(&NewTask { title: "B".into(), client_ids: vec![client], due_date: Some("2000-01-01".into()), priority: Priority::Urgent, ..Default::default() }).unwrap();
    let doing = s.status_by_name("En cours").unwrap().id;
    s.move_task(a, doing, 0).unwrap();
    s.move_task(b, doing, 0).unwrap();
    let col = s.list_tasks(&TaskQuery { status_id: Some(doing), sort: Sort::Kanban, ..Default::default() }).unwrap();
    assert_eq!(col.iter().map(|t| t.id).collect::<Vec<_>>(), vec![b, a]);
    let ct = s.client_tasks(client).unwrap();
    assert_eq!((ct.open.len(), ct.overdue.len(), ct.urgent.len(), ct.done.len()), (2, 1, 1, 0));
    assert_eq!(s.get_client(client).unwrap().open_count, 2);
}

#[test]
fn reminders_follow_due_date() {
    let (_d, mut s) = store();
    let id = s.create_task(&NewTask { title: "Rappel".into(), due_date: Some("2000-01-01".into()), ..Default::default() }).unwrap();
    s.apply_default_reminders(id).unwrap();
    let due = s.due_reminders(chrono::Utc::now()).unwrap();
    assert_eq!(due.len(), 2);
    for r in &due {
        s.mark_reminder_fired(r.reminder_id).unwrap();
    }
    assert!(s.due_reminders(chrono::Utc::now()).unwrap().is_empty());
    s.update_task(id, &TaskPatch { due_date: Some(Some("2001-01-01".into())), ..Default::default() }).unwrap();
    assert_eq!(s.due_reminders(chrono::Utc::now()).unwrap().len(), 2, "échéance modifiée → rappels réarmés");
    s.add_reminder(id, ReminderKind::At, Some("2999-01-01 08:00"), 0).unwrap();
    assert_eq!(s.due_reminders(chrono::Utc::now()).unwrap().len(), 2);
}

#[test]
fn timer_and_templates() {
    let (_d, mut s) = store();
    let a = s.quick_add("Chrono A").unwrap();
    let b = s.quick_add("Chrono B").unwrap();
    s.start_timer(a).unwrap();
    s.start_timer(b).unwrap();
    assert_eq!(s.running_timer().unwrap().map(|r| r.0), Some(b));
    s.stop_timer(b).unwrap();
    s.add_time(a, 3600).unwrap();
    assert!(s.elapsed_secs(a).unwrap() >= 3600);

    s.add_step(a, "Étape 1", "", None).unwrap();
    let tpl = s.template_from_task(a, "Modèle chrono").unwrap();
    let c = s.create_from_template(tpl, Some("Depuis modèle")).unwrap();
    assert_eq!(s.get_task(c).unwrap().title, "Depuis modèle");
    assert_eq!(s.list_steps(c).unwrap().len(), 1);
}

#[test]
fn boards_layout_is_saved() {
    let (_d, mut s) = store();
    let a = s.quick_add("Post-it").unwrap();
    let board = s.first_board().unwrap();
    assert_eq!(s.add_open_tasks_to_board(board).unwrap(), 1);
    s.move_card(board, a, 500.0, 250.0).unwrap();
    s.resize_card(board, a, 300.0, 200.0).unwrap();
    s.set_card_color(board, a, "#BBF7D0").unwrap();
    s.save_board_view(board, -100.0, 50.0, 1.5).unwrap();
    let c = &s.board_cards(board).unwrap()[0];
    assert_eq!((c.x, c.y, c.w, c.h, c.color.as_str()), (500.0, 250.0, 300.0, 200.0, "#bbf7d0"));
    assert_eq!(s.get_board(board).unwrap().zoom, 1.5);
    let g = s.add_group(board, "Semaine", 0.0, 0.0).unwrap();
    assert_eq!(s.board_groups(board).unwrap()[0].id, g);
}

#[test]
fn backup_verify_and_restore() {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::at(dir.path());
    let zip;
    {
        let mut s = Store::open(paths.clone()).unwrap();
        let id = s.quick_add("Avant sauvegarde").unwrap();
        s.add_attachment_bytes(id, "a.txt", b"contenu", None).unwrap();
        zip = backup::create_backup(&s, None).unwrap();
        let m = backup::verify_backup(&zip).unwrap();
        assert_eq!((m.tasks, m.attachments), (1, 1));
        s.quick_add("Après sauvegarde").unwrap();
        assert!(s.integrity_check().unwrap().is_empty());
    }
    backup::restore_backup(&paths, &zip).unwrap();
    let s = Store::open(paths.clone()).unwrap();
    let all = s.list_tasks(&TaskQuery::default()).unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].title, "Avant sauvegarde");
    let att = &s.list_attachments(all[0].id).unwrap()[0];
    assert_eq!(s.read_attachment(att.id).unwrap(), b"contenu");
    assert_eq!(s.list_tasks(&TaskQuery { search: Some("avant".into()), ..Default::default() }).unwrap().len(), 1);
    assert!(backup::list_backups(&paths).unwrap().iter().any(|b| b.file_name.starts_with("avant-restauration")));
}

#[test]
fn intraday_backups_are_light_rotated_and_keep_attachments() {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::at(dir.path());
    let zip;
    let att_id;
    {
        let mut s = Store::open(paths.clone()).unwrap();
        let id = s.quick_add("Matin").unwrap();
        att_id = s.add_attachment_bytes(id, "plan.txt", b"plan", None).unwrap();
        zip = backup::create_intraday_backup(&s).unwrap();
        assert!(zip.file_name().unwrap().to_string_lossy().starts_with("jour-"));
        let m = backup::verify_backup(&zip).unwrap();
        assert!(m.db_only);
        assert!(backup::data_changed_within(&paths, 5));
        assert_eq!(backup::last_auto_backup_minutes(&paths), Some(0));
        s.quick_add("Après-midi").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        backup::create_intraday_backup(&s).unwrap();
    }
    assert_eq!(backup::rotate_intraday(&paths, 1).unwrap(), 1);
    assert_eq!(backup::list_backups(&paths).unwrap().iter().filter(|b| b.file_name.starts_with("jour-")).count(), 1);
    backup::restore_backup(&paths, &zip).unwrap_err();
    let latest = backup::list_backups(&paths).unwrap().into_iter().find(|b| b.file_name.starts_with("jour-")).unwrap();
    backup::restore_backup(&paths, &latest.path).unwrap();
    let s = Store::open(paths).unwrap();
    assert_eq!(s.list_tasks(&TaskQuery::default()).unwrap().len(), 2);
    assert_eq!(s.read_attachment(att_id).unwrap(), b"plan");
}

#[test]
fn corrupted_backup_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let bad = dir.path().join("faux.zip");
    std::fs::write(&bad, b"pas une archive").unwrap();
    assert!(backup::verify_backup(&bad).is_err());
    let paths = Paths::at(dir.path().join("data"));
    assert!(backup::restore_backup(&paths, &bad).is_err());
}

#[test]
fn share_export_import_round_trip() {
    let (dir, mut s) = store();
    let client = s.create_client(&ClientInput { name: "Martin".into(), company: "Martin SA".into(), ..Default::default() }).unwrap();
    let id = s
        .create_task(&NewTask {
            title: "Tâche partagée".into(),
            description: "Détails".into(),
            client_ids: vec![client],
            steps: vec!["Un".into(), "Deux".into()],
            due_date: Some("2030-05-01".into()),
            ..Default::default()
        })
        .unwrap();
    s.add_note(id, "note", "Première note").unwrap();
    s.add_attachment_bytes(id, "capture.png", &png_bytes(), None).unwrap();
    let shared = share::shared_task(&s, id).unwrap();
    let text = share::to_text(&shared);
    assert!(text.contains("Tâche partagée") && text.contains("Martin (Martin SA)") && text.contains("- [ ] Un"));
    let zip = dir.path().join("export.zip");
    share::export_task_zip(&s, id, &zip).unwrap();

    let r = share::import_task_zip(&mut s, &zip, share::ImportMode::SkipExisting).unwrap();
    assert!(r.already_existed);
    assert_eq!(r.task_id, id);

    let (_d2, mut other) = store();
    let r = share::import_task_zip(&mut other, &zip, share::ImportMode::SkipExisting).unwrap();
    assert!(!r.already_existed && r.warnings.is_empty(), "{:?}", r.warnings);
    let d = other.task_detail(r.task_id).unwrap();
    assert_eq!(d.task.title, "Tâche partagée");
    assert_eq!(d.task.uid, shared.uid);
    assert_eq!(d.steps.len(), 2);
    assert_eq!(d.notes.len(), 1);
    assert_eq!(d.attachments.len(), 1);
    assert!(d.attachments[0].is_image);
    assert_eq!(d.task.clients[0].name, "Martin");

    let copy = share::import_task_zip(&mut other, &zip, share::ImportMode::CreateCopy).unwrap();
    assert_ne!(copy.task_id, r.task_id);
    assert_ne!(other.get_task(copy.task_id).unwrap().uid, shared.uid);
}

#[test]
fn import_rejects_foreign_archives() {
    let (dir, mut s) = store();
    let zip_path = dir.path().join("x.zip");
    {
        let mut z = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
        z.start_file("run.bat", zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut z, b"echo hack").unwrap();
        z.finish().unwrap();
    }
    assert!(share::import_task_zip(&mut s, &zip_path, share::ImportMode::CreateCopy).is_err());
}

#[test]
fn mcp_settings_round_trip() {
    let (_d, mut s) = store();
    let mut m = s.mcp_settings();
    assert!(!m.enabled);
    assert_eq!(m.permission, McpPermission::ReadOnly);
    m.enabled = true;
    m.permission = McpPermission::ReadWrite;
    s.set_mcp_settings(&m).unwrap();
    assert_eq!(s.mcp_settings().permission, McpPermission::ReadWrite);
}

#[test]
fn reopen_keeps_data_and_schema() {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut s = Store::open(Paths::at(dir.path())).unwrap();
        s.quick_add("Persistante").unwrap();
    }
    let s = Store::open(Paths::at(dir.path())).unwrap();
    assert_eq!(s.count_tasks(&TaskQuery::default()).unwrap(), 1);
}
