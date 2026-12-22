//! Stockage des pièces jointes sur disque : nom interne aléatoire,
//! écriture atomique, empreinte SHA-256 et miniatures PNG.

use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{invalid, not_found, Error};
use crate::paths::Paths;
use crate::Result;

pub const MAX_ATTACHMENT_BYTES: u64 = 1024 * 1024 * 1024;
pub const THUMB_SIZE: u32 = 320;

#[derive(Debug, Clone)]
pub struct StoredFile {
    pub stored_name: String,
    pub size: i64,
    pub sha256: String,
    pub mime: String,
    pub is_image: bool,
    pub width: Option<i64>,
    pub height: Option<i64>,
}

/// Nom affichable sûr : sans chemin, sans caractères de contrôle ni réservés Windows.
pub fn sanitize_file_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let mut out: String = base
        .chars()
        .map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c })
        .collect();
    out = out.trim().trim_matches('.').to_string();
    let stem = out.split('.').next().unwrap_or("").to_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "LPT1", "LPT2", "LPT3"];
    if out.is_empty() || reserved.contains(&stem.as_str()) {
        out = format!("fichier{}", if out.is_empty() { String::new() } else { format!("_{out}") });
    }
    if out.chars().count() > 150 {
        let ext = extension(&out);
        let keep: String = out.chars().take(140).collect();
        out = if ext.is_empty() { keep } else { format!("{keep}.{ext}") };
    }
    out
}

pub fn extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .filter(|e| e.len() <= 10 && e.chars().all(|c| c.is_ascii_alphanumeric()))
        .unwrap_or_default()
}

pub fn mime_for(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "txt" | "log" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "json" => "application/json",
        "xml" => "application/xml",
        "html" | "htm" => "text/html",
        "zip" => "application/zip",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "odt" => "application/vnd.oasis.opendocument.text",
        "eml" => "message/rfc822",
        _ => "application/octet-stream",
    }
}

pub fn is_raster_image(mime: &str) -> bool {
    matches!(mime, "image/png" | "image/jpeg" | "image/gif" | "image/bmp" | "image/webp")
}

/// Le nom interne doit être `<uuid>.<ext>` : empêche toute sortie du dossier.
pub fn check_stored_name(name: &str) -> Result<()> {
    let ok = !name.is_empty()
        && name.len() <= 64
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
        && !name.contains("..");
    if ok {
        Ok(())
    } else {
        Err(invalid("nom de fichier interne invalide"))
    }
}

fn new_stored_name(ext: &str) -> String {
    let id = uuid::Uuid::new_v4().to_string();
    if ext.is_empty() {
        id
    } else {
        format!("{id}.{ext}")
    }
}

/// Copie `src` dans le stockage (flux, sans tout charger en mémoire).
pub fn store_file(paths: &Paths, src: &Path, display_name: &str) -> Result<StoredFile> {
    let meta = std::fs::metadata(src).map_err(|_| not_found(format!("fichier {}", src.display())))?;
    if !meta.is_file() {
        return Err(invalid(format!("{} n'est pas un fichier", src.display())));
    }
    if meta.len() > MAX_ATTACHMENT_BYTES {
        return Err(invalid("fichier trop volumineux (1 Go maximum)"));
    }
    let reader = BufReader::new(File::open(src)?);
    write_stream(paths, reader, display_name)
}

pub fn store_bytes(paths: &Paths, bytes: &[u8], display_name: &str) -> Result<StoredFile> {
    if bytes.len() as u64 > MAX_ATTACHMENT_BYTES {
        return Err(invalid("fichier trop volumineux (1 Go maximum)"));
    }
    write_stream(paths, bytes, display_name)
}

fn write_stream(paths: &Paths, mut reader: impl Read, display_name: &str) -> Result<StoredFile> {
    let ext = extension(display_name);
    let stored_name = new_stored_name(&ext);
    let final_path = paths.attachment(&stored_name);
    let tmp = paths.attachments().join(format!(".{stored_name}.part"));
    let mut hasher = Sha256::new();
    let mut size: u64 = 0;
    {
        let mut out = File::create(&tmp)?;
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            out.write_all(&buf[..n])?;
            size += n as u64;
        }
        out.sync_all()?;
    }
    std::fs::rename(&tmp, &final_path)?;
    let sha256 = hex(&hasher.finalize());
    let mime = mime_for(&ext).to_string();
    let mut f = StoredFile { stored_name, size: size as i64, sha256, is_image: is_raster_image(&mime), mime, width: None, height: None };
    if f.is_image {
        match make_thumbnail(paths, &f.stored_name) {
            Ok((w, h)) => {
                f.width = Some(w as i64);
                f.height = Some(h as i64);
            }
            Err(_) => f.is_image = false,
        }
    }
    Ok(f)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Génère la miniature (PNG ≤ 320 px). Retourne les dimensions de l'original.
pub fn make_thumbnail(paths: &Paths, stored_name: &str) -> Result<(u32, u32)> {
    check_stored_name(stored_name)?;
    let img = image::ImageReader::open(paths.attachment(stored_name))?
        .with_guessed_format()?
        .decode()?;
    let (w, h) = (img.width(), img.height());
    let thumb = img.thumbnail(THUMB_SIZE, THUMB_SIZE);
    let tmp = paths.thumbs().join(format!(".{stored_name}.part"));
    thumb.save_with_format(&tmp, image::ImageFormat::Png)?;
    std::fs::rename(&tmp, paths.thumb(stored_name))?;
    Ok((w, h))
}

/// Chemin de la miniature, régénérée si elle a disparu.
pub fn thumbnail_path(paths: &Paths, stored_name: &str) -> Result<PathBuf> {
    check_stored_name(stored_name)?;
    let p = paths.thumb(stored_name);
    if !p.exists() {
        make_thumbnail(paths, stored_name)?;
    }
    Ok(p)
}

/// Encode une image RGBA (presse-papiers) en PNG.
pub fn encode_png(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>> {
    let buf = image::RgbaImage::from_raw(width, height, rgba.to_vec())
        .ok_or_else(|| Error::Image("dimensions incohérentes".into()))?;
    let mut out = std::io::Cursor::new(Vec::new());
    buf.write_to(&mut out, image::ImageFormat::Png)?;
    Ok(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_sanitized() {
        assert_eq!(sanitize_file_name("..\\..\\Windows\\system.ini"), "system.ini");
        assert_eq!(sanitize_file_name("a/b/c:d?.png"), "c_d_.png");
        assert_eq!(sanitize_file_name("CON.txt"), "fichier_CON.txt");
        assert_eq!(sanitize_file_name(""), "fichier");
        assert!(check_stored_name("../x").is_err());
        assert!(check_stored_name("0f8e-12.png").is_ok());
    }
}
