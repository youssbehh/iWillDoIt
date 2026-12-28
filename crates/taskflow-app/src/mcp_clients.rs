//! Configuration du serveur MCP de iWillDoIt dans les assistants IA qui savent
//! lancer un serveur MCP local (STDIO) : Claude Desktop, Cursor, VS Code, Windsurf,
//! Gemini CLI, Codex, LM Studio. ChatGPT n'accepte que des serveurs distants (HTTPS).

use std::path::PathBuf;

use serde_json::{json, Value};

#[derive(Clone, Copy)]
enum Format {
    /// `{"mcpServers": {"iwilldoit": {...}}}`
    McpServers,
    /// `{"servers": {"iwilldoit": {"type": "stdio", ...}}}` (VS Code)
    Servers,
    /// `[mcp_servers.iwilldoit]` (Codex, TOML)
    CodexToml,
}

pub struct Client {
    pub name: &'static str,
    path: fn() -> Option<PathBuf>,
    format: Format,
}

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)
}

fn appdata() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

pub const CLIENTS: [Client; 7] = [
    Client { name: "Claude Desktop", path: || Some(appdata()?.join("Claude").join("claude_desktop_config.json")), format: Format::McpServers },
    Client { name: "Cursor", path: || Some(home()?.join(".cursor").join("mcp.json")), format: Format::McpServers },
    Client { name: "VS Code (Copilot)", path: || Some(appdata()?.join("Code").join("User").join("mcp.json")), format: Format::Servers },
    Client { name: "Windsurf", path: || Some(home()?.join(".codeium").join("windsurf").join("mcp_config.json")), format: Format::McpServers },
    Client { name: "Gemini CLI", path: || Some(home()?.join(".gemini").join("settings.json")), format: Format::McpServers },
    Client { name: "Codex (OpenAI)", path: || Some(home()?.join(".codex").join("config.toml")), format: Format::CodexToml },
    Client { name: "LM Studio", path: || Some(home()?.join(".lmstudio").join("mcp.json")), format: Format::McpServers },
];

pub fn server_exe() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("iwilldoit-mcp.exe")))
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "iwilldoit-mcp.exe".into())
}

fn toml_string(s: &str) -> String {
    format!("'{}'", s.replace('\'', ""))
}

/// Extrait de configuration à coller dans le fichier de l'assistant.
pub fn snippet(c: &Client) -> String {
    let exe = server_exe();
    match c.format {
        Format::McpServers => {
            serde_json::to_string_pretty(&json!({ "mcpServers": { "iwilldoit": { "command": exe, "args": [] } } })).unwrap_or_default()
        }
        Format::Servers => serde_json::to_string_pretty(&json!({ "servers": { "iwilldoit": { "type": "stdio", "command": exe, "args": [] } } }))
            .unwrap_or_default(),
        Format::CodexToml => format!("[mcp_servers.iwilldoit]\ncommand = {}\nargs = []\n", toml_string(&exe)),
    }
}

pub fn config_path(c: &Client) -> Option<PathBuf> {
    (c.path)()
}

pub fn is_configured(c: &Client) -> bool {
    config_path(c).and_then(|p| std::fs::read_to_string(p).ok()).is_some_and(|s| s.contains("iwilldoit-mcp"))
}

/// Ajoute iWillDoIt au fichier de configuration (copie `.bak` de l'original), sans toucher au reste.
pub fn configure(c: &Client) -> Result<PathBuf, String> {
    let path = config_path(c).ok_or("dossier utilisateur introuvable")?;
    let existing = std::fs::read_to_string(&path).ok();
    if let Some(text) = &existing {
        std::fs::write(path.with_extension(format!("{}.bak", path.extension().and_then(|e| e.to_str()).unwrap_or("cfg"))), text)
            .map_err(|e| format!("copie de sécurité impossible : {e}"))?;
    }
    let exe = server_exe();
    let new_text = match c.format {
        Format::CodexToml => {
            let mut text = existing.unwrap_or_default();
            if text.contains("[mcp_servers.iwilldoit]") {
                return Ok(path);
            }
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(&format!("\n[mcp_servers.iwilldoit]\ncommand = {}\nargs = []\n", toml_string(&exe)));
            text
        }
        Format::McpServers | Format::Servers => {
            let mut root: Value = match existing.as_deref().map(str::trim) {
                None | Some("") => json!({}),
                Some(t) => serde_json::from_str(t)
                    .map_err(|_| "fichier illisible (commentaires ?) : copiez la configuration et collez-la à la main".to_string())?,
            };
            let (key, entry) = match c.format {
                Format::Servers => ("servers", json!({ "type": "stdio", "command": exe, "args": [] })),
                _ => ("mcpServers", json!({ "command": exe, "args": [] })),
            };
            let obj = root.as_object_mut().ok_or("le fichier ne contient pas un objet JSON")?;
            let servers = obj.entry(key).or_insert_with(|| json!({}));
            servers.as_object_mut().ok_or("section des serveurs invalide")?.insert("iwilldoit".into(), entry);
            serde_json::to_string_pretty(&root).map_err(|e| e.to_string())? + "\n"
        }
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, new_text).map_err(|e| format!("écriture impossible : {e}"))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snippets_name_the_server() {
        for c in &CLIENTS {
            let s = snippet(c);
            assert!(s.contains("iwilldoit") && s.contains("iwilldoit-mcp"), "{}", c.name);
        }
    }
}
