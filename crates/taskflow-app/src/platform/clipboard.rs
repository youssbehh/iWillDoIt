//! Presse-papiers : texte (partage) et images (captures collées avec Ctrl+V).

pub struct ClipImage {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

pub fn set_text(text: &str) -> Result<(), String> {
    arboard::Clipboard::new()
        .and_then(|mut c| c.set_text(text.to_string()))
        .map_err(|e| format!("presse-papiers indisponible : {e}"))
}

pub fn get_text() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}

/// Image du presse-papiers, s'il y en a une.
pub fn get_image() -> Option<ClipImage> {
    let img = arboard::Clipboard::new().ok()?.get_image().ok()?;
    Some(ClipImage { rgba: img.bytes.into_owned(), width: img.width as u32, height: img.height as u32 })
}

/// Fichiers copiés dans l'Explorateur (Ctrl+C sur des fichiers) : arboard ne les
/// expose pas ; on reconnaît au moins un chemin collé en texte.
pub fn get_file_paths() -> Vec<std::path::PathBuf> {
    get_text()
        .map(|t| {
            t.lines()
                .map(|l| std::path::PathBuf::from(l.trim().trim_matches('"')))
                .filter(|p| p.is_file())
                .collect()
        })
        .unwrap_or_default()
}
