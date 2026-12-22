//! Exécution des outils. Tout passe par les services de `Store` :
//! aucune requête SQL directe, aucun chemin de fichier fourni par l'appelant.

use base64::Engine;
use serde_json::{json, Value};
use taskflow_core::store::{LabelKind, StepPatch};
use taskflow_core::{ClientInput, NewTask, Priority, ProjectInput, Sort, Store, TaskPatch, TaskQuery, View};

use crate::args::Args;
use crate::content;

#[derive(Debug)]
pub struct ToolError(pub String);

impl From<taskflow_core::Error> for ToolError {
    fn from(e: taskflow_core::Error) -> Self {
        ToolError(e.to_string())
    }
}

pub struct ToolOutput {
    pub data: Value,
    pub extra: Vec<Value>,
    pub task_id: Option<i64>,
}

impl ToolOutput {
    fn data(v: Value) -> Self {
        ToolOutput { data: v, extra: vec![], task_id: None }
    }
    fn task(v: Value, id: i64) -> Self {
        ToolOutput { data: v, extra: vec![], task_id: Some(id) }
    }
}

type R = Result<ToolOutput, ToolError>;

fn to_json<T: serde::Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

pub fn dispatch(store: &mut Store, name: &str, args: &Value) -> R {
    let a = Args(args);
    match name {
        "list_tasks" => list_tasks(store, &a),
        "get_task" => get_task(store, &a),
        "search_tasks" => search_tasks(store, &a),
        "create_task" => create_task(store, &a),
        "update_task" => update_task(store, &a),
        "delete_task" => delete_task(store, &a),
        "add_task_note" => {
            let id = a.id("task_id")?;
            let kind = a.opt_str("kind")?.unwrap_or_else(|| "note".into());
            let note_id = store.add_note(id, &kind, &a.str("content")?)?;
            Ok(ToolOutput::task(json!({ "note_id": note_id, "task_id": id }), id))
        }
        "list_task_steps" => {
            let id = a.id("task_id")?;
            let steps = store.list_steps(id)?;
            let done = steps.iter().filter(|s| s.done).count();
            let pct = if steps.is_empty() { 0 } else { done * 100 / steps.len() };
            Ok(ToolOutput::task(json!({ "task_id": id, "done": done, "total": steps.len(), "percent": pct, "steps": to_json(&steps) }), id))
        }
        "add_task_step" => {
            let id = a.id("task_id")?;
            let sid = store.add_step(id, &a.str("title")?, &a.opt_str("description")?.unwrap_or_default(), a.opt_str("due_date")?)?;
            Ok(ToolOutput::task(json!({ "step_id": sid, "task_id": id }), id))
        }
        "update_task_step" => {
            let sid = a.id("step_id")?;
            let p = StepPatch {
                title: a.opt_str("title")?,
                description: a.opt_str("description")?,
                done: a.opt_bool("done")?,
                due_date: a.clearable_str("due_date")?,
            };
            store.update_step(sid, &p)?;
            let step = store.get_step(sid)?;
            Ok(ToolOutput::task(to_json(&step), step.task_id))
        }
        "complete_task_step" => {
            let sid = a.id("step_id")?;
            store.set_step_done(sid, a.opt_bool("done")?.unwrap_or(true))?;
            let step = store.get_step(sid)?;
            Ok(ToolOutput::task(to_json(&step), step.task_id))
        }
        "list_clients" => Ok(ToolOutput::data(json!({ "clients": to_json(&store.list_clients(None)?) }))),
        "search_clients" => Ok(ToolOutput::data(json!({ "clients": to_json(&store.list_clients(Some(&a.str("query")?))?) }))),
        "get_client" => {
            let id = a.id("client_id")?;
            Ok(ToolOutput::data(json!({ "client": to_json(&store.get_client(id)?), "tasks": to_json(&store.client_tasks(id)?) })))
        }
        "create_client" => {
            let c = ClientInput {
                name: a.str("name")?,
                company: a.opt_str("company")?.unwrap_or_default(),
                email: a.opt_str("email")?.unwrap_or_default(),
                phone: a.opt_str("phone")?.unwrap_or_default(),
                description: a.opt_str("description")?.unwrap_or_default(),
                notes: a.opt_str("notes")?.unwrap_or_default(),
            };
            let id = store.create_client(&c)?;
            store.log_tool_call(None, "create_client", "write", &format!("client {id} créé"))?;
            Ok(ToolOutput::data(json!({ "client_id": id })))
        }
        "list_projects" => {
            let all = a.opt_bool("include_archived")?.unwrap_or(false);
            Ok(ToolOutput::data(json!({ "projects": to_json(&store.list_projects(all)?) })))
        }
        "get_project" => {
            let id = a.id("project_id")?;
            let q = TaskQuery { project_id: Some(id), include_done: true, include_subtasks: true, limit: Some(500), ..Default::default() };
            Ok(ToolOutput::data(json!({ "project": to_json(&store.get_project(id)?), "tasks": to_json(&store.list_tasks(&q)?) })))
        }
        "create_project" => {
            let p = ProjectInput {
                name: a.str("name")?,
                description: a.opt_str("description")?.unwrap_or_default(),
                color: a.opt_str("color")?.unwrap_or_default(),
                status: a.opt_str("status")?.unwrap_or_default(),
            };
            let id = store.create_project(&p)?;
            store.log_tool_call(None, "create_project", "write", &format!("projet {id} créé"))?;
            Ok(ToolOutput::data(json!({ "project_id": id })))
        }
        "update_project" => {
            let id = a.id("project_id")?;
            let cur = store.get_project(id)?;
            let p = ProjectInput {
                name: a.opt_str("name")?.unwrap_or(cur.name),
                description: a.opt_str("description")?.unwrap_or(cur.description),
                color: a.opt_str("color")?.unwrap_or(cur.color),
                status: a.opt_str("status")?.unwrap_or(cur.status),
            };
            store.update_project(id, &p)?;
            store.log_tool_call(None, "update_project", "write", &format!("projet {id} modifié"))?;
            Ok(ToolOutput::data(to_json(&store.get_project(id)?)))
        }
        "list_statuses" => Ok(ToolOutput::data(json!({ "statuses": to_json(&store.list_statuses()?) }))),
        "get_task_history" => {
            let id = a.id("task_id")?;
            let limit = a.limit(100, 500)? as usize;
            let mut h = store.task_history(id)?;
            h.truncate(limit);
            Ok(ToolOutput::task(json!({ "task_id": id, "history": to_json(&h) }), id))
        }
        "list_attachments" => {
            let id = a.id("task_id")?;
            Ok(ToolOutput::task(json!({ "task_id": id, "attachments": to_json(&store.list_attachments(id)?) }), id))
        }
        "get_attachment" => {
            let att = store.get_attachment(a.id("attachment_id")?)?;
            let (meta, extra) = content::attachment_content(store, &att)?;
            Ok(ToolOutput { data: meta, extra, task_id: Some(att.task_id) })
        }
        "add_attachment" => add_attachment(store, &a),
        "get_task_image" => get_task_image(store, &a),
        "get_dashboard_summary" => Ok(ToolOutput::data(to_json(&store.dashboard()?))),
        other => Err(ToolError(format!("outil inconnu : {other}"))),
    }
}

fn parse_view(v: Option<String>) -> Result<View, ToolError> {
    Ok(match v.as_deref().unwrap_or("all") {
        "all" => View::All,
        "today" => View::Today,
        "upcoming" => View::Upcoming,
        "urgent" => View::Urgent,
        "mine" => View::Mine,
        "archived" => View::Archived,
        "trash" => View::Trash,
        o => return Err(ToolError(format!("vue inconnue : {o}"))),
    })
}

fn parse_sort(v: Option<String>) -> Result<Sort, ToolError> {
    Ok(match v.as_deref().unwrap_or("smart") {
        "smart" => Sort::Smart,
        "created" => Sort::Created,
        "due" => Sort::Due,
        "priority" => Sort::Priority,
        "status" => Sort::Status,
        "updated" => Sort::Updated,
        "title" => Sort::Title,
        o => return Err(ToolError(format!("tri inconnu : {o}"))),
    })
}

fn tag_ids(store: &mut Store, names: Option<Vec<String>>) -> Result<Option<Vec<i64>>, ToolError> {
    let Some(names) = names else { return Ok(None) };
    let mut ids = Vec::new();
    for n in names.iter().filter(|n| !n.trim().is_empty()) {
        ids.push(store.ensure_label(LabelKind::Tag, n)?);
    }
    Ok(Some(ids))
}

fn list_tasks(store: &mut Store, a: &Args) -> R {
    let mut q = TaskQuery {
        view: parse_view(a.opt_str("view")?)?,
        project_id: a.opt_id("project_id")?,
        client_id: a.opt_id("client_id")?,
        include_done: a.opt_bool("include_done")?.unwrap_or(false),
        include_subtasks: a.opt_bool("include_subtasks")?.unwrap_or(false),
        overdue_only: a.opt_bool("overdue_only")?.unwrap_or(false),
        sort: parse_sort(a.opt_str("sort")?)?,
        limit: Some(a.limit(50, 200)?),
        offset: a.offset()?,
        ..Default::default()
    };
    if let Some(s) = a.opt_str("status")? {
        q.status_id = Some(store.status_by_name(&s)?.id);
        q.include_done = true;
    }
    if let Some(p) = a.opt_str("min_priority")? {
        q.min_priority = Some(Priority::parse(&p)?);
    }
    if let Some(tag) = a.opt_str("tag")? {
        match store.list_labels(LabelKind::Tag)?.into_iter().find(|l| l.name.eq_ignore_ascii_case(&tag)) {
            Some(l) => q.tag_ids.push(l.id),
            None => return Ok(ToolOutput::data(json!({ "total": 0, "tasks": [] }))),
        }
    }
    let total = store.count_tasks(&TaskQuery { limit: None, ..q.clone() })?;
    let tasks = store.list_tasks(&q)?;
    Ok(ToolOutput::data(json!({ "total": total, "offset": q.offset, "count": tasks.len(), "tasks": to_json(&tasks) })))
}

fn get_task(store: &mut Store, a: &Args) -> R {
    let id = a.id("task_id")?;
    let d = store.task_detail(id)?;
    let pct = if d.steps_total == 0 { 0 } else { d.steps_done * 100 / d.steps_total };
    let mut v = to_json(&d);
    v["progress_percent"] = json!(pct);
    v["time_spent"] = json!(taskflow_core::time::format_duration(store.elapsed_secs(id)?));
    Ok(ToolOutput::task(v, id))
}

fn search_tasks(store: &mut Store, a: &Args) -> R {
    let query = a.str("query")?;
    let q = TaskQuery {
        search: Some(query.clone()),
        include_done: a.opt_bool("include_done")?.unwrap_or(true),
        include_subtasks: true,
        limit: Some(a.limit(30, 200)?),
        ..Default::default()
    };
    let mut tasks = store.list_tasks(&q)?;
    let archived = store.list_tasks(&TaskQuery { view: View::Archived, ..q.clone() })?;
    tasks.extend(archived);
    Ok(ToolOutput::data(json!({ "query": query, "count": tasks.len(), "tasks": to_json(&tasks) })))
}

fn create_task(store: &mut Store, a: &Args) -> R {
    let status_id = match a.opt_str("status")? {
        Some(s) => Some(store.status_by_name(&s)?.id),
        None => None,
    };
    let category_id = match a.opt_str("category")?.filter(|c| !c.trim().is_empty()) {
        Some(c) => Some(store.ensure_label(LabelKind::Category, &c)?),
        None => None,
    };
    let t = NewTask {
        title: a.str("title")?,
        description: a.opt_str("description")?.unwrap_or_default(),
        notes: a.opt_str("notes")?.unwrap_or_default(),
        priority: a.opt_str("priority")?.map(|p| Priority::parse(&p)).transpose()?.unwrap_or_default(),
        status_id,
        category_id,
        project_id: a.opt_id("project_id")?,
        parent_id: a.opt_id("parent_id")?,
        start_date: a.opt_str("start_date")?,
        due_date: a.opt_str("due_date")?,
        start_time: a.opt_str("start_time")?,
        end_time: a.opt_str("end_time")?,
        tag_ids: tag_ids(store, a.str_list("tags")?)?.unwrap_or_default(),
        client_ids: a.id_list("client_ids")?.unwrap_or_default(),
        steps: a.str_list("steps")?.unwrap_or_default(),
        is_mine: a.opt_bool("is_mine")?,
    };
    let id = store.create_task(&t)?;
    store.apply_default_reminders(id)?;
    Ok(ToolOutput::task(to_json(&store.task_summary(id)?), id))
}

fn update_task(store: &mut Store, a: &Args) -> R {
    let id = a.id("task_id")?;
    let status_id = match a.opt_str("status")? {
        Some(s) => Some(store.status_by_name(&s)?.id),
        None => None,
    };
    let category_id = match a.clearable_str("category")? {
        Some(Some(c)) => Some(Some(store.ensure_label(LabelKind::Category, &c)?)),
        Some(None) => Some(None),
        None => None,
    };
    let p = TaskPatch {
        title: a.opt_str("title")?,
        description: a.opt_str("description")?,
        notes: a.opt_str("notes")?,
        priority: a.opt_str("priority")?.map(|p| Priority::parse(&p)).transpose()?,
        status_id,
        category_id,
        project_id: a.clearable_id("project_id")?,
        parent_id: a.clearable_id("parent_id")?,
        start_date: a.clearable_str("start_date")?,
        due_date: a.clearable_str("due_date")?,
        start_time: a.clearable_str("start_time")?,
        end_time: a.clearable_str("end_time")?,
        is_mine: a.opt_bool("is_mine")?,
        tag_ids: tag_ids(store, a.str_list("tags")?)?,
        client_ids: a.id_list("client_ids")?,
    };
    store.update_task(id, &p)?;
    if a.has("due_date") {
        store.apply_default_reminders(id)?;
    }
    Ok(ToolOutput::task(to_json(&store.task_summary(id)?), id))
}

fn delete_task(store: &mut Store, a: &Args) -> R {
    let id = a.id("task_id")?;
    if a.opt_bool("confirm")? != Some(true) {
        return Err(ToolError("confirmation requise : appelez delete_task avec confirm=true".into()));
    }
    store.delete_task(id)?;
    Ok(ToolOutput::task(json!({ "task_id": id, "trashed": true, "note": "Tâche placée dans la corbeille, récupérable par l'utilisateur." }), id))
}

fn add_attachment(store: &mut Store, a: &Args) -> R {
    let id = a.id("task_id")?;
    let name = a.str("file_name")?;
    let bytes = match (a.opt_str("content_base64")?, a.opt_str("text")?) {
        (Some(b), _) => base64::engine::general_purpose::STANDARD
            .decode(b.trim())
            .map_err(|_| ToolError("content_base64 n'est pas du base64 valide".into()))?,
        (None, Some(t)) => t.into_bytes(),
        (None, None) => return Err(ToolError("fournir content_base64 ou text".into())),
    };
    if bytes.len() > 20 * 1024 * 1024 {
        return Err(ToolError("pièce jointe trop volumineuse (20 Mo max via MCP)".into()));
    }
    let att_id = store.add_attachment_bytes(id, &name, &bytes, None)?;
    Ok(ToolOutput::task(to_json(&store.get_attachment(att_id)?), id))
}

fn get_task_image(store: &mut Store, a: &Args) -> R {
    if let Some(att_id) = a.opt_id("attachment_id")? {
        let att = store.get_attachment(att_id)?;
        if !att.is_image {
            return Err(ToolError(format!("{} n'est pas une image (utilisez get_attachment)", att.file_name)));
        }
        let img = content::image_content(store, &att)?;
        let meta = json!({ "attachment_id": att.id, "task_id": att.task_id, "file_name": att.file_name, "width": att.width, "height": att.height });
        return Ok(ToolOutput { data: meta, extra: vec![img], task_id: Some(att.task_id) });
    }
    let task_id = a.opt_id("task_id")?.ok_or_else(|| ToolError("fournir attachment_id ou task_id".into()))?;
    let images: Vec<_> = store.list_attachments(task_id)?.into_iter().filter(|x| x.is_image).collect();
    let mut extra = Vec::new();
    let mut listed = Vec::new();
    for att in images.iter().take(5) {
        match content::image_content(store, att) {
            Ok(img) => {
                extra.push(json!({ "type": "text", "text": format!("Image {} — {}", att.id, att.file_name) }));
                extra.push(img);
                listed.push(json!({ "attachment_id": att.id, "file_name": att.file_name }));
            }
            Err(e) => listed.push(json!({ "attachment_id": att.id, "file_name": att.file_name, "error": e.0 })),
        }
    }
    let data = json!({ "task_id": task_id, "image_count": images.len(), "returned": listed });
    Ok(ToolOutput { data, extra, task_id: Some(task_id) })
}
