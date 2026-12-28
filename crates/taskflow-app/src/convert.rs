//! Conversions du modèle métier vers les structures de l'interface.

use std::rc::Rc;

use slint::{Color, ModelRc, SharedString, VecModel};
use std::collections::HashSet;

use taskflow_core::{time, Priority, Store, TaskSummary};

use crate::TaskRow;

pub fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(VecModel::from(v)))
}

pub fn strings(v: impl IntoIterator<Item = String>) -> ModelRc<SharedString> {
    model(v.into_iter().map(SharedString::from).collect())
}

pub fn color(hex: &str) -> Color {
    let h = hex.trim().trim_start_matches('#');
    let p = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("80"), 16).unwrap_or(128);
    if h.len() >= 6 {
        Color::from_rgb_u8(p(0), p(2), p(4))
    } else {
        Color::from_rgb_u8(100, 116, 139)
    }
}

pub fn due_text(due: Option<&str>, start: Option<&str>) -> String {
    match (due, start) {
        (Some(d), Some(t)) => format!("{} {t}", short_date(d)),
        (Some(d), None) => short_date(d),
        _ => String::new(),
    }
}

/// « Aujourd'hui », « Demain » ou « 24/12 » (année affichée si différente).
pub fn short_date(d: &str) -> String {
    let Ok(date) = chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d") else {
        return d.to_string();
    };
    let today = time::today();
    match (date - today).num_days() {
        0 => crate::i18n::tr("Aujourd'hui"),
        1 => crate::i18n::tr("Demain"),
        -1 => crate::i18n::tr("Hier"),
        _ if chrono::Datelike::year(&date) == chrono::Datelike::year(&today) => date.format("%d/%m").to_string(),
        _ => date.format("%d/%m/%Y").to_string(),
    }
}

pub fn prio_label(p: Priority) -> String {
    let s = match p {
        Priority::High => "Haute",
        Priority::Urgent => "Urgente",
        Priority::Critical => "Critique",
        _ => return String::new(),
    };
    crate::i18n::tr(s)
}

pub fn task_row(t: &TaskSummary) -> TaskRow {
    let mut meta = Vec::new();
    if let Some(p) = &t.project {
        meta.push(p.clone());
    }
    if !t.clients.is_empty() {
        meta.push(t.clients.join(", "));
    }
    TaskRow {
        id: t.id as i32,
        title: t.title.clone().into(),
        status: t.status.clone().into(),
        status_color: color(&t.status_color),
        priority: t.priority.as_i64() as i32,
        due: due_text(t.due_date.as_deref(), t.start_time.as_deref()).into(),
        overdue: t.overdue,
        done: t.is_done,
        meta: meta.join(" · ").into(),
        progress: if t.steps_total > 0 { t.steps_done as f32 / t.steps_total as f32 } else { 0.0 },
        steps: if t.steps_total > 0 { format!("{}/{}", t.steps_done, t.steps_total) } else { String::new() }.into(),
        files: t.attachment_count as i32,
        timer: t.timer_running,
        depth: 0,
        has_children: t.subtasks_total > 0,
        expanded: false,
        subs: if t.subtasks_total > 0 { format!("{}/{}", t.subtasks_done, t.subtasks_total) } else { String::new() }.into(),
        prio_label: prio_label(t.priority).into(),
        tags: strings(t.tags.iter().take(3).cloned()),
    }
}

/// Lignes avec les sous-tâches des tâches dépliées, indentées sous leur parente.
pub fn tree_rows(store: &Store, list: &[TaskSummary], expanded: &HashSet<i64>) -> ModelRc<TaskRow> {
    fn push(store: &Store, out: &mut Vec<TaskRow>, t: &TaskSummary, depth: i32, expanded: &HashSet<i64>) {
        let open = t.subtasks_total > 0 && expanded.contains(&t.id);
        out.push(TaskRow { depth, expanded: open, ..task_row(t) });
        if open && depth < 4 {
            for c in store.subtasks(t.id).unwrap_or_default() {
                push(store, out, &c, depth + 1, expanded);
            }
        }
    }
    let mut out = Vec::with_capacity(list.len());
    for t in list {
        push(store, &mut out, t, 0, expanded);
    }
    model(out)
}

pub fn size_text(bytes: i64) -> String {
    let b = bytes as f64;
    if b >= 1_048_576.0 {
        format!("{:.1} Mo", b / 1_048_576.0)
    } else if b >= 1024.0 {
        format!("{:.0} Ko", b / 1024.0)
    } else {
        format!("{bytes} o")
    }
}

/// Phrase lisible pour une ligne d'historique.
pub fn history_text(action: &str, field: Option<&str>, old: Option<&str>, new: Option<&str>, tool: Option<&str>) -> String {
    let field_label = |f: &str| match f {
        "title" => "titre",
        "description" => "description",
        "notes" => "notes",
        "priority" => "priorité",
        "status" | "status_id" => "statut",
        "due_date" => "échéance",
        "start_time" => "heure",
        "project_id" | "project" => "projet",
        "category_id" => "catégorie",
        "tags" => "étiquettes",
        "clients" => "clients",
        other => other,
    }
    .to_string();
    let base = match action {
        "create" => format!("Création « {} »", new.unwrap_or_default()),
        "update" => {
            let f = field.map(field_label).unwrap_or_else(|| "champ".into());
            match (old, new) {
                (Some(o), Some(n)) if o.len() < 60 && n.len() < 60 => format!("{f} : {o} → {n}"),
                _ => format!("{f} modifié"),
            }
        }
        "trash" => "Mise à la corbeille".into(),
        "restore" => "Restaurée".into(),
        "note_add" => "Note ajoutée".into(),
        "note_update" => "Note modifiée".into(),
        "note_delete" => "Note supprimée".into(),
        "step_add" => format!("Étape ajoutée : {}", new.unwrap_or_default()),
        "step_done" => format!("Étape terminée : {}", new.unwrap_or_default()),
        "step_undone" => format!("Étape rouverte : {}", new.unwrap_or_default()),
        "step_delete" => "Étape supprimée".into(),
        "attachment_add" => format!("Pièce jointe : {}", new.unwrap_or_default()),
        "attachment_delete" => format!("Pièce jointe supprimée : {}", old.or(new).unwrap_or_default()),
        "attachment_rename" => "Pièce jointe renommée".into(),
        "timer_start" => "Chronomètre démarré".into(),
        "timer_stop" => format!("Chronomètre arrêté ({})", new.unwrap_or_default()),
        "reminder_add" => "Rappel ajouté".into(),
        "reminder_delete" => "Rappel supprimé".into(),
        "tool_call" | "tool_failure" => format!("{} {}", tool.unwrap_or_default(), new.unwrap_or_default()),
        other => match new {
            Some(n) => format!("{other} : {n}"),
            None => other.to_string(),
        },
    };
    base
}
