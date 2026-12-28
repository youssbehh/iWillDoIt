//! Serveur MCP de iWillDoIt, transport STDIO (aucun port réseau).
//! Une ligne JSON-RPC par message ; les journaux vont sur stderr.

use std::io::{BufRead, Write};

use serde_json::{json, Value};
use taskflow_core::{Paths, Store};

use taskflow_mcp::server::Server;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("taskflow-mcp — serveur MCP de iWillDoIt (STDIO)\n\n  --home <dossier>   dossier de données\n  --print-config     affiche la configuration Claude Code");
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--home") {
        if let Some(dir) = args.get(i + 1) {
            std::env::set_var("TASKFLOW_HOME", dir);
        }
    }
    if args.iter().any(|a| a == "--print-config") {
        let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "iwilldoit-mcp".into());
        let cfg = json!({ "mcpServers": { "iwilldoit": { "type": "stdio", "command": exe, "args": [] } } });
        println!("{}", serde_json::to_string_pretty(&cfg).unwrap_or_default());
        return;
    }
    let store = match Paths::resolve().and_then(Store::open) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("taskflow-mcp : impossible d'ouvrir la base : {e}");
            std::process::exit(1);
        }
    };
    let mut server = Server::new(store);
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(Value::Array(batch)) => {
                let out: Vec<Value> = batch.into_iter().filter_map(|m| server.handle(m)).collect();
                (!out.is_empty()).then(|| Value::Array(out))
            }
            Ok(msg) => server.handle(msg),
            Err(e) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": format!("JSON invalide : {e}") } })),
        };
        if let Some(r) = reply {
            if writeln!(stdout, "{r}").and_then(|_| stdout.flush()).is_err() {
                break;
            }
        }
    }
}
