use serde_json::{json, Value};
use taskflow_core::store::{McpPermission, McpSettings};
use taskflow_core::{time, Actor, Store, APP_NAME, APP_VERSION};

use crate::handlers::{self, ToolError, ToolOutput};
use crate::tools::{self, Access};

const SUPPORTED: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "iWillDoIt est le gestionnaire de tâches local de l'utilisateur. \
Utilise list_tasks / search_tasks pour trouver une tâche, get_task pour la lire en entier, \
get_task_image pour voir les captures d'écran. Les dates sont au format AAAA-MM-JJ, les heures HH:MM. \
Les priorités : low, normal, high, urgent, critical. Les modifications ne sont possibles que si \
l'utilisateur a accordé l'accès en écriture dans iWillDoIt (Paramètres → Intégrations → Claude Code).";

pub struct Server {
    store: Store,
    protocol: String,
}

impl Server {
    pub fn new(store: Store) -> Self {
        Server { store, protocol: SUPPORTED[0].into() }
    }

    pub fn store(&mut self) -> &mut Store {
        &mut self.store
    }

    /// Traite un message JSON-RPC. `None` pour une notification.
    pub fn handle(&mut self, msg: Value) -> Option<Value> {
        let id = msg.get("id").cloned();
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("").to_string();
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        let id = id?;
        let result = match method.as_str() {
            "initialize" => Ok(self.initialize(&params)),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tools::catalog() })),
            "tools/call" => Ok(self.call(&params)),
            "resources/list" => Ok(json!({ "resources": [] })),
            "prompts/list" => Ok(json!({ "prompts": [] })),
            _ => Err((-32601, format!("méthode inconnue : {method}"))),
        };
        Some(match result {
            Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
            Err((code, message)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }),
        })
    }

    fn initialize(&mut self, params: &Value) -> Value {
        let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or("");
        self.protocol = if SUPPORTED.contains(&asked) { asked.to_string() } else { SUPPORTED[0].to_string() };
        let client = params.pointer("/clientInfo/name").and_then(Value::as_str).unwrap_or("client MCP");
        let _ = self.store.set_setting("mcp.last_seen", &time::now());
        let _ = self.store.set_setting("mcp.client_name", &client.chars().take(80).collect::<String>());
        json!({
            "protocolVersion": self.protocol,
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": { "name": APP_NAME.to_lowercase(), "title": APP_NAME, "version": APP_VERSION },
            "instructions": INSTRUCTIONS
        })
    }

    fn call(&mut self, params: &Value) -> Value {
        let name = params.get("name").and_then(Value::as_str).unwrap_or("").to_string();
        let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
        let task_hint = args.get("task_id").and_then(Value::as_i64);
        let outcome = self.authorize(&name).and_then(|access| {
            self.store.set_actor(Actor::claude(&name));
            let r = handlers::dispatch(&mut self.store, &name, &args);
            self.store.set_actor(Actor::user());
            r.map(|out| (access, out))
        });
        let _ = self.store.set_setting("mcp.last_seen", &time::now());
        match outcome {
            Ok((access, out)) => {
                if access == Access::Read && self.store.setting_bool("mcp.log_reads", true) {
                    let _ = self.store.log_tool_call(out.task_id.or(task_hint), &name, "read", "ok");
                }
                render(out)
            }
            Err(e) => {
                let _ = self.store.log_tool_failure(task_hint, &name, &e.0);
                json!({ "content": [{ "type": "text", "text": e.0 }], "isError": true })
            }
        }
    }

    /// Contrôle côté serveur : activation, niveau d'accès, actions destructrices.
    fn authorize(&self, name: &str) -> Result<Access, ToolError> {
        let access = tools::access_of(name).ok_or_else(|| ToolError(format!("outil inconnu : {name}")))?;
        let s: McpSettings = self.store.mcp_settings();
        if !s.enabled {
            return Err(ToolError(
                "L'accès de Claude Code est désactivé dans iWillDoIt. L'utilisateur peut l'activer dans Paramètres → Intégrations → Claude Code."
                    .into(),
            ));
        }
        match access {
            Access::Read => Ok(access),
            Access::Write | Access::Destructive if s.permission == McpPermission::ReadOnly => Err(ToolError(
                "Accès en lecture seule : l'utilisateur n'a pas autorisé Claude Code à modifier les données.".into(),
            )),
            Access::Destructive if !s.allow_destructive => Err(ToolError(
                "Les actions destructrices ne sont pas autorisées. L'utilisateur peut les permettre dans Paramètres → Intégrations → Claude Code."
                    .into(),
            )),
            _ => Ok(access),
        }
    }
}

fn render(out: ToolOutput) -> Value {
    let mut content = vec![json!({ "type": "text", "text": serde_json::to_string_pretty(&out.data).unwrap_or_default() })];
    content.extend(out.extra);
    json!({ "content": content, "isError": false })
}
