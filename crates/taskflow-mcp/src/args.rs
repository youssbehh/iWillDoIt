//! Lecture et validation des arguments d'outils.

use serde_json::Value;

use crate::handlers::ToolError;

pub struct Args<'a>(pub &'a Value);

type R<T> = Result<T, ToolError>;

fn err(msg: String) -> ToolError {
    ToolError(msg)
}

impl<'a> Args<'a> {
    fn get(&self, k: &str) -> Option<&'a Value> {
        self.0.get(k)
    }

    pub fn has(&self, k: &str) -> bool {
        self.get(k).is_some()
    }

    pub fn id(&self, k: &str) -> R<i64> {
        self.opt_id(k)?.ok_or_else(|| err(format!("paramètre obligatoire manquant : {k}")))
    }

    pub fn opt_id(&self, k: &str) -> R<Option<i64>> {
        match self.get(k) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => match v.as_i64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())) {
                Some(n) if n > 0 => Ok(Some(n)),
                _ => Err(err(format!("{k} doit être un entier positif"))),
            },
        }
    }

    /// Champ effaçable : absent → None, null → Some(None), valeur → Some(Some(v)).
    pub fn clearable_id(&self, k: &str) -> R<Option<Option<i64>>> {
        match self.get(k) {
            None => Ok(None),
            Some(Value::Null) => Ok(Some(None)),
            Some(_) => Ok(Some(self.opt_id(k)?)),
        }
    }

    pub fn str(&self, k: &str) -> R<String> {
        self.opt_str(k)?.ok_or_else(|| err(format!("paramètre obligatoire manquant : {k}")))
    }

    pub fn opt_str(&self, k: &str) -> R<Option<String>> {
        match self.get(k) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) => {
                if s.len() > 1_000_000 {
                    return Err(err(format!("{k} est trop long")));
                }
                Ok(Some(s.clone()))
            }
            Some(_) => Err(err(format!("{k} doit être une chaîne"))),
        }
    }

    pub fn clearable_str(&self, k: &str) -> R<Option<Option<String>>> {
        match self.get(k) {
            None => Ok(None),
            Some(Value::Null) => Ok(Some(None)),
            Some(_) => Ok(Some(self.opt_str(k)?.filter(|s| !s.trim().is_empty()))),
        }
    }

    pub fn opt_bool(&self, k: &str) -> R<Option<bool>> {
        match self.get(k) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Bool(b)) => Ok(Some(*b)),
            Some(_) => Err(err(format!("{k} doit être un booléen"))),
        }
    }

    pub fn limit(&self, default: i64, max: i64) -> R<i64> {
        match self.get("limit") {
            None | Some(Value::Null) => Ok(default),
            Some(v) => v.as_i64().filter(|n| *n >= 1).map(|n| n.min(max)).ok_or_else(|| err("limit doit être ≥ 1".into())),
        }
    }

    pub fn offset(&self) -> R<i64> {
        Ok(self.get("offset").and_then(Value::as_i64).unwrap_or(0).max(0))
    }

    pub fn str_list(&self, k: &str) -> R<Option<Vec<String>>> {
        match self.get(k) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Array(a)) => a
                .iter()
                .map(|v| v.as_str().map(str::to_string).ok_or_else(|| err(format!("{k} doit contenir des chaînes"))))
                .collect::<R<Vec<_>>>()
                .map(Some),
            Some(_) => Err(err(format!("{k} doit être une liste"))),
        }
    }

    pub fn id_list(&self, k: &str) -> R<Option<Vec<i64>>> {
        match self.get(k) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Array(a)) => a
                .iter()
                .map(|v| v.as_i64().filter(|n| *n > 0).ok_or_else(|| err(format!("{k} doit contenir des entiers positifs"))))
                .collect::<R<Vec<_>>>()
                .map(Some),
            Some(_) => Err(err(format!("{k} doit être une liste"))),
        }
    }
}
