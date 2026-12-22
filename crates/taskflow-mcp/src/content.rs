//! Conversion des pièces jointes en contenus MCP (image, texte, ressource).

use base64::Engine;
use serde_json::{json, Value};
use taskflow_core::{Attachment, Store};

use crate::handlers::ToolError;

const MAX_IMAGE_SIDE: u32 = 1568;
const MAX_IMAGE_BYTES: usize = 3_500_000;
const MAX_TEXT_BYTES: usize = 400_000;
const MAX_BLOB_BYTES: usize = 10 * 1024 * 1024;

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn is_text(mime: &str, name: &str) -> bool {
    mime.starts_with("text/")
        || matches!(mime, "application/json" | "application/xml")
        || [".log", ".ini", ".yml", ".yaml", ".toml", ".sql", ".rs", ".py", ".js", ".ts", ".php", ".cs"]
            .iter()
            .any(|e| name.to_lowercase().ends_with(e))
}

/// Image redimensionnée (≤ 1568 px) pour rester lisible par le modèle sans excès de taille.
pub fn image_content(store: &Store, a: &Attachment) -> Result<Value, ToolError> {
    let bytes = store.read_attachment(a.id).map_err(|e| ToolError(e.to_string()))?;
    let img = image::load_from_memory(&bytes).map_err(|e| ToolError(format!("image illisible ({}) : {e}", a.file_name)))?;
    let fits = img.width() <= MAX_IMAGE_SIDE && img.height() <= MAX_IMAGE_SIDE && bytes.len() <= MAX_IMAGE_BYTES;
    if fits && matches!(a.mime.as_str(), "image/png" | "image/jpeg" | "image/gif" | "image/webp") {
        return Ok(json!({ "type": "image", "data": b64(&bytes), "mimeType": a.mime }));
    }
    let img = if img.width() > MAX_IMAGE_SIDE || img.height() > MAX_IMAGE_SIDE {
        img.resize(MAX_IMAGE_SIDE, MAX_IMAGE_SIDE, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let mut png = std::io::Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png).map_err(|e| ToolError(e.to_string()))?;
    let png = png.into_inner();
    if png.len() <= MAX_IMAGE_BYTES {
        return Ok(json!({ "type": "image", "data": b64(&png), "mimeType": "image/png" }));
    }
    let mut jpg = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(img.to_rgb8())
        .write_to(&mut jpg, image::ImageFormat::Jpeg)
        .map_err(|e| ToolError(e.to_string()))?;
    Ok(json!({ "type": "image", "data": b64(&jpg.into_inner()), "mimeType": "image/jpeg" }))
}

/// Contenu adapté au type : image, texte ou ressource binaire intégrée.
pub fn attachment_content(store: &Store, a: &Attachment) -> Result<(Value, Vec<Value>), ToolError> {
    let path = store.attachment_path(a.id).map_err(|e| ToolError(e.to_string()))?;
    let meta = json!({
        "id": a.id, "task_id": a.task_id, "file_name": a.file_name, "mime": a.mime, "size": a.size,
        "is_image": a.is_image, "width": a.width, "height": a.height, "created_at": a.created_at,
        "local_path": path.display().to_string()
    });
    if a.is_image {
        return Ok((meta, vec![image_content(store, a)?]));
    }
    if is_text(&a.mime, &a.file_name) {
        let bytes = store.read_attachment(a.id).map_err(|e| ToolError(e.to_string()))?;
        let truncated = bytes.len() > MAX_TEXT_BYTES;
        let slice = &bytes[..bytes.len().min(MAX_TEXT_BYTES)];
        let mut text = String::from_utf8_lossy(slice).to_string();
        if truncated {
            text.push_str("\n… [contenu tronqué]");
        }
        return Ok((meta, vec![json!({ "type": "text", "text": text })]));
    }
    if (a.size as usize) <= MAX_BLOB_BYTES {
        let bytes = store.read_attachment(a.id).map_err(|e| ToolError(e.to_string()))?;
        let res = json!({
            "type": "resource",
            "resource": { "uri": format!("taskflow://attachment/{}", a.id), "mimeType": a.mime, "blob": b64(&bytes) }
        });
        return Ok((meta, vec![res]));
    }
    let note = json!({ "type": "text", "text": format!(
        "Fichier trop volumineux pour être transmis ({} Mo). Chemin local en lecture : {}",
        a.size / 1_048_576, path.display()) });
    Ok((meta, vec![note]))
}
