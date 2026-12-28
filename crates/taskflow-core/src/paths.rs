use std::path::{Path, PathBuf};

use crate::{Result, APP_NAME};

/// Ancien nom de l'application (dossier de données à reprendre).
const LEGACY_NAME: &str = "TaskFlow";

/// Emplacement des données. Ordre de résolution :
/// 1. variable d'environnement `TASKFLOW_HOME` ;
/// 2. mode portable : fichier `portable.flag` à côté de l'exécutable → `./data` ;
/// 3. fichier `location.txt` du dossier par défaut (dossier choisi dans les paramètres) ;
/// 4. dossier par défaut (`%APPDATA%\iWillDoIt` sous Windows).
#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Paths { root: root.into() }
    }

    pub fn resolve() -> Result<Self> {
        if let Ok(home) = std::env::var("TASKFLOW_HOME") {
            if !home.trim().is_empty() {
                return Self::prepared(PathBuf::from(home));
            }
        }
        if let Some(dir) = exe_dir() {
            if dir.join("portable.flag").exists() {
                return Self::prepared(dir.join("data"));
            }
        }
        let default = Self::default_root();
        if let Some(legacy) = Self::migrate_legacy(&default) {
            return Self::prepared(legacy);
        }
        if let Ok(custom) = std::fs::read_to_string(default.join("location.txt")) {
            let custom = custom.trim();
            if !custom.is_empty() {
                return Self::prepared(PathBuf::from(custom));
            }
        }
        Self::prepared(default)
    }

    /// L'application s'appelait « TaskFlow » : son dossier de données est renommé au
    /// premier lancement. Si c'est impossible (base ouverte par un ancien serveur MCP),
    /// l'ancien dossier est utilisé tel quel et le renommage est retenté au lancement suivant.
    fn migrate_legacy(default: &Path) -> Option<PathBuf> {
        if default.exists() {
            return None;
        }
        let legacy = default.parent()?.join(LEGACY_NAME);
        if !legacy.join("taskflow.db").exists() {
            return None;
        }
        match std::fs::rename(&legacy, default) {
            Ok(()) => None,
            Err(_) => Some(legacy),
        }
    }

    pub fn default_root() -> PathBuf {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("XDG_DATA_HOME").map(PathBuf::from))
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .unwrap_or_else(|| PathBuf::from("."));
        base.join(APP_NAME)
    }

    fn prepared(root: PathBuf) -> Result<Self> {
        let p = Paths { root };
        p.ensure()?;
        Ok(p)
    }

    pub fn ensure(&self) -> Result<()> {
        for d in [self.root.clone(), self.attachments(), self.thumbs(), self.backups()] {
            std::fs::create_dir_all(d)?;
        }
        Ok(())
    }

    pub fn db(&self) -> PathBuf {
        self.root.join("taskflow.db")
    }
    pub fn attachments(&self) -> PathBuf {
        self.root.join("attachments")
    }
    pub fn thumbs(&self) -> PathBuf {
        self.root.join("thumbs")
    }
    pub fn backups(&self) -> PathBuf {
        self.root.join("backups")
    }
    pub fn lock_file(&self) -> PathBuf {
        self.root.join("backup.lock")
    }
    pub fn attachment(&self, stored_name: &str) -> PathBuf {
        self.attachments().join(stored_name)
    }
    pub fn thumb(&self, stored_name: &str) -> PathBuf {
        self.thumbs().join(format!("{stored_name}.png"))
    }

    /// Écrit le dossier de données personnalisé (effectif au prochain démarrage).
    pub fn set_custom_location(dir: &Path) -> Result<()> {
        let default = Self::default_root();
        std::fs::create_dir_all(&default)?;
        std::fs::write(default.join("location.txt"), dir.to_string_lossy().as_bytes())?;
        Ok(())
    }
}

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}
