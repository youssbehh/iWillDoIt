//! Langue de l'interface. Les textes des fichiers .slint sont traduits par Slint
//! (`@tr`, traductions intégrées) ; ceux construits en Rust passent par [`tr`], qui lit
//! le même fichier .po. Un texte peut contenir des valeurs : `{}` dans le msgid.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::OnceLock;

const EN_PO: &str = include_str!("../translations/en/LC_MESSAGES/taskflow-app.po");

thread_local! {
    static ENGLISH: Cell<bool> = const { Cell::new(false) };
}

pub const LANGS: [(&str, &str); 2] = [("fr", "Français"), ("en", "English")];

fn unquote(s: &str) -> String {
    let s = s.trim();
    let s = s.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(s);
    s.replace("\\\"", "\"").replace("\\n", "\n").replace("\\\\", "\\")
}

fn catalog() -> &'static (HashMap<String, String>, Vec<(Vec<String>, String)>) {
    static C: OnceLock<(HashMap<String, String>, Vec<(Vec<String>, String)>)> = OnceLock::new();
    C.get_or_init(|| {
        let mut exact = HashMap::new();
        let mut patterns = Vec::new();
        let mut id: Option<String> = None;
        for line in EN_PO.lines() {
            if let Some(rest) = line.strip_prefix("msgid ") {
                id = Some(unquote(rest));
            } else if let Some(rest) = line.strip_prefix("msgstr ") {
                if let Some(k) = id.take().filter(|k| !k.is_empty()) {
                    let v = unquote(rest);
                    if k.contains("{}") {
                        patterns.push((k.split("{}").map(str::to_string).collect(), v.clone()));
                    }
                    exact.insert(k, v);
                }
            }
        }
        (exact, patterns)
    })
}

pub fn set_english(on: bool) {
    ENGLISH.with(|e| e.set(on));
}

pub fn is_english() -> bool {
    ENGLISH.with(|e| e.get())
}

/// Valeurs `{}` de `msg` d'après les morceaux fixes `parts`, si le message suit ce modèle.
fn capture(parts: &[String], msg: &str) -> Option<Vec<String>> {
    let first = parts.first()?;
    let mut rest = msg.strip_prefix(first.as_str())?;
    let mut values = Vec::new();
    for (i, part) in parts.iter().enumerate().skip(1) {
        let last = i == parts.len() - 1;
        let pos = if last {
            if !rest.ends_with(part.as_str()) {
                return None;
            }
            rest.len() - part.len()
        } else if part.is_empty() {
            return None;
        } else {
            rest.find(part.as_str())?
        };
        values.push(rest[..pos].to_string());
        rest = &rest[pos + part.len()..];
    }
    Some(values)
}

/// Traduit un texte (avec ou sans valeurs insérées) si l'anglais est choisi.
pub fn tr(msg: &str) -> String {
    if !is_english() {
        return msg.to_string();
    }
    let (exact, patterns) = catalog();
    if let Some(t) = exact.get(msg) {
        return t.clone();
    }
    for (parts, target) in patterns {
        if let Some(values) = capture(parts, msg) {
            let mut out = String::new();
            let mut vals = values.into_iter();
            let mut pieces = target.split("{}").peekable();
            while let Some(p) = pieces.next() {
                out.push_str(p);
                if pieces.peek().is_some() {
                    out.push_str(&vals.next().unwrap_or_default());
                }
            }
            return out;
        }
    }
    msg.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_and_pattern_messages_are_translated() {
        set_english(true);
        assert_eq!(tr("Toutes les tâches"), "All tasks");
        assert_eq!(tr("Tâche ajoutée : Appeler Dupont"), "Task added: Appeler Dupont");
        assert_eq!(tr("{} configuré ({}). Redémarrez-le pour voir TaskFlow.").len() > 0, true);
        assert_eq!(tr("Cursor configuré (C:\\x\\mcp.json). Redémarrez-le pour voir TaskFlow."), "Cursor set up (C:\\x\\mcp.json). Restart it to see TaskFlow.");
        assert_eq!(tr("Texte inconnu"), "Texte inconnu");
        set_english(false);
        assert_eq!(tr("Toutes les tâches"), "Toutes les tâches");
    }

    #[test]
    fn every_slint_string_has_a_translation() {
        let (exact, _) = catalog();
        for f in ["app", "widgets", "views", "detail", "pages", "types"] {
            let src = std::fs::read_to_string(format!("{}/ui/{f}.slint", env!("CARGO_MANIFEST_DIR"))).unwrap();
            for piece in src.split("@tr(\"").skip(1) {
                let id = piece.split("\")").next().unwrap();
                assert!(exact.contains_key(id), "traduction manquante : {id}");
            }
        }
    }
}
