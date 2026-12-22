use serde_json::{json, Value};
use taskflow_core::store::{McpPermission, McpSettings};
use taskflow_core::{NewTask, Paths, Store};
use taskflow_mcp::server::Server;

fn server() -> (tempfile::TempDir, Server) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(Paths::at(dir.path())).unwrap();
    (dir, Server::new(store))
}

fn grant(s: &mut Server, permission: McpPermission, destructive: bool) {
    s.store()
        .set_mcp_settings(&McpSettings { enabled: true, permission, allow_destructive: destructive, last_seen: None, client_name: None })
        .unwrap();
}

fn call(s: &mut Server, name: &str, args: Value) -> Value {
    s.handle(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } }))
        .unwrap()["result"]
        .clone()
}

fn data(r: &Value) -> Value {
    assert_eq!(r["isError"], false, "{r}");
    serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap()
}

fn png() -> Vec<u8> {
    let rgba: Vec<u8> = (0..64 * 48).flat_map(|i| [(i % 255) as u8, 20, 200, 255]).collect();
    taskflow_core::storage::encode_png(&rgba, 64, 48).unwrap()
}

#[test]
fn handshake_and_catalog() {
    let (_d, mut s) = server();
    let init = s
        .handle(json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "claude-code", "version": "2" } } }))
        .unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    assert!(init["result"]["capabilities"]["tools"].is_object());
    assert!(s.handle(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    let list = s.handle(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })).unwrap();
    let names: Vec<&str> = list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    for required in [
        "list_tasks", "get_task", "search_tasks", "create_task", "update_task", "delete_task", "add_task_note",
        "list_task_steps", "add_task_step", "update_task_step", "complete_task_step", "list_clients", "get_client",
        "create_client", "search_clients", "list_projects", "get_project", "get_task_history", "list_attachments",
        "get_attachment", "add_attachment", "get_task_image", "get_dashboard_summary",
    ] {
        assert!(names.contains(&required), "outil manquant : {required}");
    }
    assert_eq!(s.store().mcp_settings().client_name.as_deref(), Some("claude-code"));
    let unknown = s.handle(json!({ "jsonrpc": "2.0", "id": 3, "method": "nope" })).unwrap();
    assert_eq!(unknown["error"]["code"], -32601);
}

#[test]
fn disabled_and_read_only_are_enforced() {
    let (_d, mut s) = server();
    let r = call(&mut s, "list_tasks", json!({}));
    assert_eq!(r["isError"], true);
    assert!(r["content"][0]["text"].as_str().unwrap().contains("désactivé"));

    grant(&mut s, McpPermission::ReadOnly, false);
    assert_eq!(call(&mut s, "list_tasks", json!({}))["isError"], false);
    let r = call(&mut s, "create_task", json!({ "title": "Interdit" }));
    assert_eq!(r["isError"], true);
    assert!(r["content"][0]["text"].as_str().unwrap().contains("lecture seule"));
    assert_eq!(data(&call(&mut s, "list_tasks", json!({})))["total"], 0);

    let failures = s.store().history_by_origin("claude", 10).unwrap();
    assert!(failures.iter().any(|h| h.tool.as_deref() == Some("create_task") && h.result.as_deref().unwrap_or("").starts_with("erreur")));
}

#[test]
fn write_flow_is_logged_as_claude() {
    let (_d, mut s) = server();
    grant(&mut s, McpPermission::ReadWrite, false);
    let client = data(&call(&mut s, "create_client", json!({ "name": "ACME", "email": "a@acme.fr" })))["client_id"].as_i64().unwrap();
    let created = data(&call(&mut s, "create_task", json!({
        "title": "Analyser le ticket", "priority": "urgent", "due_date": "2030-02-01",
        "tags": ["support"], "client_ids": [client], "steps": ["Reproduire", "Corriger"]
    })));
    let id = created["id"].as_i64().unwrap();
    assert_eq!(created["priority"], "urgent");
    assert_eq!(created["steps_total"], 2);

    let updated = data(&call(&mut s, "update_task", json!({ "task_id": id, "status": "En cours", "due_date": null })));
    assert_eq!(updated["status"], "En cours");
    assert!(updated["due_date"].is_null());

    let steps = data(&call(&mut s, "list_task_steps", json!({ "task_id": id })));
    let step = steps["steps"][0]["id"].as_i64().unwrap();
    data(&call(&mut s, "complete_task_step", json!({ "step_id": step })));
    data(&call(&mut s, "add_task_note", json!({ "task_id": id, "content": "Cause trouvée" })));
    let detail = data(&call(&mut s, "get_task", json!({ "task_id": id })));
    assert_eq!(detail["progress_percent"], 50);
    assert_eq!(detail["notes"][0]["content"], "Cause trouvée");

    let found = data(&call(&mut s, "search_tasks", json!({ "query": "ticket" })));
    assert_eq!(found["count"], 1);

    let hist = data(&call(&mut s, "get_task_history", json!({ "task_id": id })));
    let entries = hist["history"].as_array().unwrap();
    assert!(entries.iter().any(|h| h["origin"] == "claude" && h["tool"] == "update_task" && h["field"] == "status"));
    assert!(entries.iter().any(|h| h["origin"] == "claude" && h["tool"] == "create_task" && h["action"] == "create"));
    assert!(entries.iter().any(|h| h["origin"] == "claude" && h["tool"] == "get_task" && h["action"] == "read"));
}

#[test]
fn destructive_actions_need_permission_and_confirmation() {
    let (_d, mut s) = server();
    let id = s.store().create_task(&NewTask { title: "Fragile".into(), ..Default::default() }).unwrap();
    grant(&mut s, McpPermission::ReadWrite, false);
    assert_eq!(call(&mut s, "delete_task", json!({ "task_id": id, "confirm": true }))["isError"], true);
    grant(&mut s, McpPermission::ReadWrite, true);
    assert_eq!(call(&mut s, "delete_task", json!({ "task_id": id, "confirm": false }))["isError"], true);
    data(&call(&mut s, "delete_task", json!({ "task_id": id, "confirm": true })));
    let trash = data(&call(&mut s, "list_tasks", json!({ "view": "trash" })));
    assert_eq!(trash["total"], 1, "tâche récupérable dans la corbeille");
}

#[test]
fn images_and_attachments_are_really_readable() {
    let (_d, mut s) = server();
    let id = s.store().create_task(&NewTask { title: "Bug visuel".into(), ..Default::default() }).unwrap();
    let img = s.store().add_attachment_bytes(id, "capture.png", &png(), None).unwrap();
    let txt = s.store().add_attachment_bytes(id, "log.txt", b"ERREUR ligne 42", None).unwrap();
    let pdf = s.store().add_attachment_bytes(id, "doc.pdf", b"%PDF-1.4 test", None).unwrap();
    grant(&mut s, McpPermission::ReadOnly, false);

    let r = call(&mut s, "get_task_image", json!({ "attachment_id": img }));
    assert_eq!(r["content"][1]["type"], "image");
    assert_eq!(r["content"][1]["mimeType"], "image/png");
    let decoded = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, r["content"][1]["data"].as_str().unwrap()).unwrap();
    assert_eq!(image::load_from_memory(&decoded).unwrap().width(), 64);

    let all = call(&mut s, "get_task_image", json!({ "task_id": id }));
    assert_eq!(data(&all)["image_count"], 1);

    let t = call(&mut s, "get_attachment", json!({ "attachment_id": txt }));
    assert_eq!(t["content"][1]["text"], "ERREUR ligne 42");
    let p = call(&mut s, "get_attachment", json!({ "attachment_id": pdf }));
    assert_eq!(p["content"][1]["type"], "resource");
    assert_eq!(p["content"][1]["resource"]["mimeType"], "application/pdf");

    let not_image = call(&mut s, "get_task_image", json!({ "attachment_id": txt }));
    assert_eq!(not_image["isError"], true);

    std::fs::remove_file(s.store().attachment_path(img).unwrap()).unwrap();
    let missing = call(&mut s, "get_task_image", json!({ "attachment_id": img }));
    assert_eq!(missing["isError"], true);
    assert!(missing["content"][0]["text"].as_str().unwrap().contains("manquant"));
}

#[test]
fn add_attachment_accepts_content_not_paths() {
    let (_d, mut s) = server();
    let id = s.store().create_task(&NewTask { title: "PJ".into(), ..Default::default() }).unwrap();
    grant(&mut s, McpPermission::ReadWrite, false);
    let ok = data(&call(&mut s, "add_attachment", json!({ "task_id": id, "file_name": "../../evil.txt", "text": "salut" })));
    assert_eq!(ok["file_name"], "evil.txt");
    let bad = call(&mut s, "add_attachment", json!({ "task_id": id, "file_name": "x.bin", "content_base64": "%%%" }));
    assert_eq!(bad["isError"], true);
    let unknown = call(&mut s, "add_attachment", json!({ "task_id": id, "file_name": "x", "path": "C:/Windows/win.ini" }));
    assert_eq!(unknown["isError"], true);
}

#[test]
fn invalid_params_are_reported() {
    let (_d, mut s) = server();
    grant(&mut s, McpPermission::ReadWrite, false);
    for (tool, args) in [
        ("get_task", json!({})),
        ("get_task", json!({ "task_id": -3 })),
        ("get_task", json!({ "task_id": 999 })),
        ("create_task", json!({ "title": "x", "priority": "énorme" })),
        ("create_task", json!({ "title": "x", "due_date": "demain" })),
        ("list_tasks", json!({ "view": "partout" })),
    ] {
        assert_eq!(call(&mut s, tool, args.clone())["isError"], true, "{tool} {args}");
    }
    let d = data(&call(&mut s, "get_dashboard_summary", json!({})));
    assert_eq!(d["open_tasks"], 0);
}
