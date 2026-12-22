//! Catalogue des outils MCP : nom, description, schéma d'entrée et niveau d'accès.

use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Read,
    Write,
    Destructive,
}

struct Tool {
    name: &'static str,
    access: Access,
    description: &'static str,
    schema: fn() -> Value,
}

fn obj(props: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": required, "additionalProperties": false })
}

fn id(desc: &str) -> Value {
    json!({ "type": "integer", "minimum": 1, "description": desc })
}

fn s(desc: &str) -> Value {
    json!({ "type": "string", "description": desc })
}

fn nullable(desc: &str) -> Value {
    json!({ "type": ["string", "null"], "description": desc })
}

const PRIORITY: &str = "low | normal | high | urgent | critical";

fn task_fields() -> Value {
    json!({
        "title": s("Titre"),
        "description": s("Description complète (texte libre, Markdown accepté)"),
        "notes": s("Notes libres de la tâche"),
        "priority": { "type": "string", "enum": ["low", "normal", "high", "urgent", "critical"], "description": PRIORITY },
        "status": s("Nom du statut (voir list_statuses), ex. « En cours »"),
        "start_date": nullable("Date de début AAAA-MM-JJ (null pour effacer)"),
        "due_date": nullable("Échéance AAAA-MM-JJ (null pour effacer)"),
        "start_time": nullable("Heure de début HH:MM"),
        "end_time": nullable("Heure de fin HH:MM"),
        "project_id": { "type": ["integer", "null"], "description": "Projet (null pour retirer)" },
        "category": nullable("Nom de catégorie (créée si absente)"),
        "tags": { "type": "array", "items": { "type": "string" }, "description": "Étiquettes (remplace la liste ; créées si absentes)" },
        "client_ids": { "type": "array", "items": { "type": "integer" }, "description": "Clients associés (remplace la liste)" },
        "parent_id": { "type": ["integer", "null"], "description": "Tâche parente (sous-tâche)" },
        "is_mine": { "type": "boolean", "description": "Tâche personnelle de l'utilisateur" }
    })
}

fn with(mut base: Value, extra: Value) -> Value {
    if let (Some(b), Some(e)) = (base.as_object_mut(), extra.as_object()) {
        for (k, v) in e {
            b.insert(k.clone(), v.clone());
        }
    }
    base
}

const TOOLS: &[Tool] = &[
    Tool { name: "list_tasks", access: Access::Read, description: "Liste les tâches avec filtres (vue, statut, projet, client, étiquette, priorité minimale, retard). Retourne des résumés avec progression des étapes.", schema: || obj(json!({
        "view": { "type": "string", "enum": ["all", "today", "upcoming", "urgent", "mine", "archived", "trash"], "description": "Vue (défaut : all)" },
        "status": s("Nom du statut"), "project_id": id("Projet"), "client_id": id("Client"), "tag": s("Nom d'étiquette"),
        "min_priority": { "type": "string", "enum": ["low", "normal", "high", "urgent", "critical"] },
        "include_done": { "type": "boolean", "description": "Inclure les tâches terminées (défaut : false)" },
        "include_subtasks": { "type": "boolean" },
        "overdue_only": { "type": "boolean" },
        "sort": { "type": "string", "enum": ["smart", "created", "due", "priority", "status", "updated", "title"] },
        "limit": { "type": "integer", "minimum": 1, "maximum": 200, "description": "Défaut : 50" },
        "offset": { "type": "integer", "minimum": 0 }
    }), &[]) },
    Tool { name: "get_task", access: Access::Read, description: "Fiche complète d'une tâche : description, notes, étapes, notes datées, pièces jointes (métadonnées), sous-tâches, rappels.", schema: || obj(json!({ "task_id": id("Tâche") }), &["task_id"]) },
    Tool { name: "search_tasks", access: Access::Read, description: "Recherche plein texte (titres, descriptions, notes, étapes, clients, projets, étiquettes).", schema: || obj(json!({
        "query": s("Mots recherchés (préfixes acceptés)"),
        "include_done": { "type": "boolean", "description": "Défaut : true" },
        "limit": { "type": "integer", "minimum": 1, "maximum": 200 }
    }), &["query"]) },
    Tool { name: "create_task", access: Access::Write, description: "Crée une tâche (avec étapes optionnelles).", schema: || obj(with(task_fields(), json!({
        "steps": { "type": "array", "items": { "type": "string" }, "description": "Titres des étapes" }
    })), &["title"]) },
    Tool { name: "update_task", access: Access::Write, description: "Modifie une tâche : seuls les champs fournis changent.", schema: || obj(with(task_fields(), json!({ "task_id": id("Tâche") })), &["task_id"]) },
    Tool { name: "delete_task", access: Access::Destructive, description: "Place une tâche dans la corbeille (récupérable par l'utilisateur). Exige confirm=true et l'autorisation des actions destructrices.", schema: || obj(json!({
        "task_id": id("Tâche"), "confirm": { "type": "boolean", "description": "Doit valoir true" }
    }), &["task_id", "confirm"]) },
    Tool { name: "add_task_note", access: Access::Write, description: "Ajoute une note datée (ou un commentaire interne) à une tâche.", schema: || obj(json!({
        "task_id": id("Tâche"), "content": s("Contenu"),
        "kind": { "type": "string", "enum": ["note", "comment"], "description": "Défaut : note" }
    }), &["task_id", "content"]) },
    Tool { name: "list_task_steps", access: Access::Read, description: "Étapes d'une tâche, dans l'ordre, avec la progression.", schema: || obj(json!({ "task_id": id("Tâche") }), &["task_id"]) },
    Tool { name: "add_task_step", access: Access::Write, description: "Ajoute une étape à la fin de la liste.", schema: || obj(json!({
        "task_id": id("Tâche"), "title": s("Titre"), "description": s("Description"), "due_date": s("AAAA-MM-JJ")
    }), &["task_id", "title"]) },
    Tool { name: "update_task_step", access: Access::Write, description: "Modifie une étape (titre, description, date, état).", schema: || obj(json!({
        "step_id": id("Étape"), "title": s("Titre"), "description": s("Description"),
        "due_date": nullable("AAAA-MM-JJ ou null"), "done": { "type": "boolean" }
    }), &["step_id"]) },
    Tool { name: "complete_task_step", access: Access::Write, description: "Coche (ou décoche) une étape.", schema: || obj(json!({
        "step_id": id("Étape"), "done": { "type": "boolean", "description": "Défaut : true" }
    }), &["step_id"]) },
    Tool { name: "list_clients", access: Access::Read, description: "Liste des clients avec le nombre de tâches.", schema: || obj(json!({}), &[]) },
    Tool { name: "get_client", access: Access::Read, description: "Fiche client : coordonnées, notes, tâches ouvertes, terminées, en retard, urgentes.", schema: || obj(json!({ "client_id": id("Client") }), &["client_id"]) },
    Tool { name: "create_client", access: Access::Write, description: "Crée un client.", schema: || obj(json!({
        "name": s("Nom"), "company": s("Société"), "email": s("E-mail"), "phone": s("Téléphone"),
        "description": s("Description"), "notes": s("Notes")
    }), &["name"]) },
    Tool { name: "search_clients", access: Access::Read, description: "Recherche de clients (nom, société, e-mail).", schema: || obj(json!({ "query": s("Texte") }), &["query"]) },
    Tool { name: "list_projects", access: Access::Read, description: "Liste des projets.", schema: || obj(json!({ "include_archived": { "type": "boolean" } }), &[]) },
    Tool { name: "get_project", access: Access::Read, description: "Projet et ses tâches.", schema: || obj(json!({ "project_id": id("Projet") }), &["project_id"]) },
    Tool { name: "create_project", access: Access::Write, description: "Crée un projet.", schema: || obj(json!({
        "name": s("Nom"), "description": s("Description"), "color": s("#rrggbb"),
        "status": { "type": "string", "enum": ["active", "paused", "done", "archived"] }
    }), &["name"]) },
    Tool { name: "update_project", access: Access::Write, description: "Modifie un projet (champs fournis uniquement).", schema: || obj(json!({
        "project_id": id("Projet"), "name": s("Nom"), "description": s("Description"), "color": s("#rrggbb"),
        "status": { "type": "string", "enum": ["active", "paused", "done", "archived"] }
    }), &["project_id"]) },
    Tool { name: "list_statuses", access: Access::Read, description: "Statuts disponibles (dans l'ordre du Kanban).", schema: || obj(json!({}), &[]) },
    Tool { name: "get_task_history", access: Access::Read, description: "Historique daté d'une tâche (qui, quoi, ancienne et nouvelle valeur, origine).", schema: || obj(json!({
        "task_id": id("Tâche"), "limit": { "type": "integer", "minimum": 1, "maximum": 500 }
    }), &["task_id"]) },
    Tool { name: "list_attachments", access: Access::Read, description: "Pièces jointes d'une tâche (nom, type, taille, image ou non).", schema: || obj(json!({ "task_id": id("Tâche") }), &["task_id"]) },
    Tool { name: "get_attachment", access: Access::Read, description: "Contenu d'une pièce jointe : image renvoyée comme image, texte renvoyé comme texte, PDF et autres documents renvoyés comme ressource intégrée (≤ 10 Mo) avec leur chemin local.", schema: || obj(json!({ "attachment_id": id("Pièce jointe") }), &["attachment_id"]) },
    Tool { name: "add_attachment", access: Access::Write, description: "Ajoute une pièce jointe à une tâche, à partir d'un contenu base64 ou d'un texte (20 Mo max).", schema: || obj(json!({
        "task_id": id("Tâche"), "file_name": s("Nom du fichier avec extension"),
        "content_base64": s("Contenu binaire en base64"), "text": s("Contenu texte (alternative à content_base64)")
    }), &["task_id", "file_name"]) },
    Tool { name: "get_task_image", access: Access::Read, description: "Affiche une image/capture d'écran : par attachment_id, ou toutes les images d'une tâche (task_id, 5 max).", schema: || obj(json!({
        "attachment_id": id("Pièce jointe image"), "task_id": id("Tâche")
    }), &[]) },
    Tool { name: "get_dashboard_summary", access: Access::Read, description: "Vue d'ensemble : tâches ouvertes, du jour, en retard, urgentes, répartition par statut, échéances proches.", schema: || obj(json!({}), &[]) },
];

pub fn access_of(name: &str) -> Option<Access> {
    TOOLS.iter().find(|t| t.name == name).map(|t| t.access)
}

pub fn names() -> Vec<&'static str> {
    TOOLS.iter().map(|t| t.name).collect()
}

pub fn catalog() -> Vec<Value> {
    TOOLS
        .iter()
        .map(|t| {
            json!({
                "name": t.name,
                "description": t.description,
                "inputSchema": (t.schema)(),
                "annotations": {
                    "readOnlyHint": t.access == Access::Read,
                    "destructiveHint": t.access == Access::Destructive,
                    "idempotentHint": t.access == Access::Read,
                    "openWorldHint": false
                }
            })
        })
        .collect()
}
