//! Partage d'une tâche : texte lisible, JSON structuré, archive ZIP
//! (description + pièces jointes) et import contrôlé de cette archive.

use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::error::invalid;
use crate::model::*;
use crate::storage::sanitize_file_name;
use crate::store::LabelKind;
use crate::{time, Result, Store};

pub const TASK_FORMAT: &str = "taskflow.task/v1";
const MAX_IMPORT_FILES: usize = 500;
const MAX_IMPORT_BYTES: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SharedClient {
    pub name: String,
    pub company: String,
    pub email: String,
    pub phone: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SharedStep {
    pub title: String,
    pub description: String,
    pub done: bool,
    pub due_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SharedNote {
    pub kind: String,
    pub content: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SharedAttachment {
    pub file_name: String,
    pub path: String,
    pub mime: String,
    pub size: i64,
    pub sha256: String,
}

/// Format d'échange d'une tâche (indépendant des identifiants de la base).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SharedTask {
    pub format: String,
    pub uid: String,
    pub title: String,
    pub description: String,
    pub notes: String,
    pub priority: Priority,
    pub status: String,
    pub category: Option<String>,
    pub project: Option<String>,
    pub tags: Vec<String>,
    pub clients: Vec<SharedClient>,
    pub start_date: Option<String>,
    pub due_date: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub time_spent_secs: i64,
    pub created_at: String,
    pub updated_at: String,
    pub steps: Vec<SharedStep>,
    pub comments: Vec<SharedNote>,
    pub attachments: Vec<SharedAttachment>,
}

pub fn shared_task(store: &Store, id: i64) -> Result<SharedTask> {
    let d = store.task_detail(id)?;
    let t = d.task;
    let mut clients = Vec::new();
    for c in &t.clients {
        let c = store.get_client(c.id)?;
        clients.push(SharedClient { name: c.name, company: c.company, email: c.email, phone: c.phone });
    }
    Ok(SharedTask {
        format: TASK_FORMAT.into(),
        uid: t.uid,
        title: t.title,
        description: t.description,
        notes: t.notes,
        priority: t.priority,
        status: t.status.map(|s| s.name).unwrap_or_default(),
        category: t.category.map(|c| c.name),
        project: t.project,
        tags: t.tags.into_iter().map(|l| l.name).collect(),
        clients,
        start_date: t.start_date,
        due_date: t.due_date,
        start_time: t.start_time,
        end_time: t.end_time,
        time_spent_secs: t.time_spent_secs,
        created_at: t.created_at,
        updated_at: t.updated_at,
        steps: d
            .steps
            .into_iter()
            .map(|s| SharedStep { title: s.title, description: s.description, done: s.done, due_date: s.due_date })
            .collect(),
        comments: d
            .notes
            .into_iter()
            .map(|n| SharedNote { kind: n.kind, content: n.content, created_at: n.created_at })
            .collect(),
        attachments: d
            .attachments
            .into_iter()
            .map(|a| SharedAttachment {
                path: format!("attachments/{}", a.file_name),
                file_name: a.file_name,
                mime: a.mime,
                size: a.size,
                sha256: a.sha256,
            })
            .collect(),
    })
}

/// Texte complet, lisible, à coller dans un e-mail ou une messagerie.
pub fn to_text(t: &SharedTask) -> String {
    let mut s = format!("# {}\n\n", t.title);
    s += &format!("Priorité : {}  ·  Statut : {}\n", t.priority.label(), t.status);
    if let Some(p) = &t.project {
        s += &format!("Projet : {p}\n");
    }
    if let Some(c) = &t.category {
        s += &format!("Catégorie : {c}\n");
    }
    if !t.clients.is_empty() {
        let names: Vec<String> = t
            .clients
            .iter()
            .map(|c| if c.company.is_empty() { c.name.clone() } else { format!("{} ({})", c.name, c.company) })
            .collect();
        s += &format!("Clients : {}\n", names.join(", "));
    }
    if !t.tags.is_empty() {
        s += &format!("Étiquettes : {}\n", t.tags.join(", "));
    }
    if let Some(d) = &t.start_date {
        s += &format!("Début : {}\n", time::display_date(d));
    }
    if let Some(d) = &t.due_date {
        s += &format!("Échéance : {}\n", time::display_date(d));
    }
    if t.start_time.is_some() || t.end_time.is_some() {
        s += &format!("Horaires : {} – {}\n", t.start_time.as_deref().unwrap_or("?"), t.end_time.as_deref().unwrap_or("?"));
    }
    if t.time_spent_secs > 0 {
        s += &format!("Temps passé : {}\n", time::format_duration(t.time_spent_secs));
    }
    if !t.description.trim().is_empty() {
        s += &format!("\n## Description\n{}\n", t.description.trim());
    }
    if !t.notes.trim().is_empty() {
        s += &format!("\n## Notes\n{}\n", t.notes.trim());
    }
    if !t.steps.is_empty() {
        let done = t.steps.iter().filter(|x| x.done).count();
        s += &format!("\n## Étapes ({done}/{})\n", t.steps.len());
        for st in &t.steps {
            s += &format!("- [{}] {}\n", if st.done { "x" } else { " " }, st.title);
        }
    }
    if !t.comments.is_empty() {
        s += "\n## Notes datées\n";
        for n in &t.comments {
            s += &format!("- {} : {}\n", time::display_ts(&n.created_at), n.content.replace('\n', "\n  "));
        }
    }
    if !t.attachments.is_empty() {
        s += "\n## Pièces jointes\n";
        for a in &t.attachments {
            s += &format!("- {} ({} Ko)\n", a.file_name, (a.size + 1023) / 1024);
        }
    }
    s
}

pub fn to_json(t: &SharedTask) -> Result<String> {
    Ok(serde_json::to_string_pretty(t)?)
}

pub fn export_task_zip(store: &Store, id: i64, dest: &Path) -> Result<()> {
    let shared = shared_task(store, id)?;
    let tmp = dest.with_extension("zip.part");
    {
        let mut zip = ZipWriter::new(BufWriter::new(File::create(&tmp)?));
        let deflate = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file("task.json", deflate)?;
        zip.write_all(to_json(&shared)?.as_bytes())?;
        zip.start_file("task.md", deflate)?;
        zip.write_all(to_text(&shared).as_bytes())?;
        for a in store.list_attachments(id)? {
            let path = store.attachment_path(a.id)?;
            zip.start_file(format!("attachments/{}", a.file_name), deflate.large_file(true))?;
            std::io::copy(&mut BufReader::new(File::open(path)?), &mut zip)?;
        }
        zip.finish()?.flush()?;
    }
    std::fs::rename(&tmp, dest)?;
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportMode {
    /// Si la tâche existe déjà (même identifiant universel), ne rien faire.
    SkipExisting,
    /// Toujours créer une nouvelle tâche (copie).
    CreateCopy,
}

#[derive(Debug, Clone, Default)]
pub struct ImportReport {
    pub task_id: i64,
    pub already_existed: bool,
    pub warnings: Vec<String>,
}

/// Importe une tâche exportée. Les fichiers sont copiés dans le stockage
/// sous un nom interne aléatoire : rien n'est jamais exécuté.
pub fn import_task_zip(store: &mut Store, src: &Path, mode: ImportMode) -> Result<ImportReport> {
    let mut zip = ZipArchive::new(BufReader::new(File::open(src)?))?;
    if zip.len() > MAX_IMPORT_FILES {
        return Err(invalid("archive trop volumineuse (trop de fichiers)"));
    }
    let total: u64 = (0..zip.len()).filter_map(|i| zip.by_index(i).ok().map(|f| f.size())).sum();
    if total > MAX_IMPORT_BYTES {
        return Err(invalid("archive trop volumineuse"));
    }
    let shared: SharedTask = {
        let mut f = zip.by_name("task.json").map_err(|_| invalid("task.json absent : ce n'est pas une tâche iWillDoIt"))?;
        let mut s = String::new();
        f.by_ref().take(16 * 1024 * 1024).read_to_string(&mut s)?;
        serde_json::from_str(&s).map_err(|e| invalid(format!("task.json illisible : {e}")))?
    };
    if shared.format != TASK_FORMAT {
        return Err(invalid(format!("format inconnu : {}", shared.format)));
    }
    let mut report = ImportReport::default();
    if let Some(existing) = store.task_id_by_uid(&shared.uid)? {
        if mode == ImportMode::SkipExisting {
            report.task_id = existing;
            report.already_existed = true;
            return Ok(report);
        }
    }
    let id = import_shared(store, &shared, &mut report)?;
    report.task_id = id;
    for a in &shared.attachments {
        let name = sanitize_file_name(&a.file_name);
        let entry = format!("attachments/{}", a.file_name);
        let mut bytes = Vec::new();
        match zip.by_name(&entry) {
            Ok(mut f) => {
                f.by_ref().take(crate::storage::MAX_ATTACHMENT_BYTES).read_to_end(&mut bytes)?;
            }
            Err(_) => {
                report.warnings.push(format!("pièce jointe absente de l'archive : {}", a.file_name));
                continue;
            }
        }
        if let Err(e) = store.add_attachment_bytes(id, &name, &bytes, None) {
            report.warnings.push(format!("{} : {e}", a.file_name));
        }
    }
    Ok(report)
}

/// Crée la tâche à partir du format d'échange (clients, projet, étiquettes rapprochés par nom).
pub fn import_shared(store: &mut Store, t: &SharedTask, report: &mut ImportReport) -> Result<i64> {
    let status_id = store.status_by_name(&t.status).ok().map(|s| s.id);
    let project_id = match t.project.as_deref().filter(|p| !p.trim().is_empty()) {
        Some(name) => Some(match store.list_projects(true)?.into_iter().find(|p| p.name.eq_ignore_ascii_case(name)) {
            Some(p) => p.id,
            None => store.create_project(&ProjectInput { name: name.into(), ..Default::default() })?,
        }),
        None => None,
    };
    let category_id = match t.category.as_deref().filter(|c| !c.trim().is_empty()) {
        Some(c) => Some(store.ensure_label(LabelKind::Category, c)?),
        None => None,
    };
    let mut tag_ids = Vec::new();
    for tag in t.tags.iter().filter(|x| !x.trim().is_empty()) {
        tag_ids.push(store.ensure_label(LabelKind::Tag, tag)?);
    }
    let mut client_ids = Vec::new();
    for c in t.clients.iter().filter(|c| !c.name.trim().is_empty()) {
        let found = store.list_clients(None)?.into_iter().find(|x| {
            x.name.eq_ignore_ascii_case(&c.name) || (!c.email.is_empty() && x.email.eq_ignore_ascii_case(&c.email))
        });
        client_ids.push(match found {
            Some(x) => x.id,
            None => store.create_client(&ClientInput {
                name: c.name.clone(),
                company: c.company.clone(),
                email: if c.email.contains('@') { c.email.clone() } else { String::new() },
                phone: c.phone.clone(),
                ..Default::default()
            })?,
        });
    }
    let check = |v: &Option<String>, f: fn(Option<String>) -> Result<Option<String>>, w: &mut Vec<String>| match f(v.clone()) {
        Ok(v) => v,
        Err(e) => {
            w.push(e.to_string());
            None
        }
    };
    let new = NewTask {
        title: t.title.clone(),
        description: t.description.clone(),
        notes: t.notes.clone(),
        priority: t.priority,
        status_id,
        category_id,
        project_id,
        start_date: check(&t.start_date, time::check_date, &mut report.warnings),
        due_date: check(&t.due_date, time::check_date, &mut report.warnings),
        start_time: check(&t.start_time, time::check_time, &mut report.warnings),
        end_time: check(&t.end_time, time::check_time, &mut report.warnings),
        tag_ids,
        client_ids,
        ..Default::default()
    };
    let uid_free = store.task_id_by_uid(&t.uid)?.is_none() && uuid::Uuid::parse_str(&t.uid).is_ok();
    let uid = uid_free.then_some(t.uid.as_str());
    let id = store.create_task_with_uid(&new, uid)?;
    for s in &t.steps {
        let sid = store.add_step(id, &s.title, &s.description, s.due_date.clone())?;
        if s.done {
            store.set_step_done(sid, true)?;
        }
    }
    for n in &t.comments {
        if !n.content.trim().is_empty() {
            store.add_note(id, &n.kind, &n.content)?;
        }
    }
    Ok(id)
}
