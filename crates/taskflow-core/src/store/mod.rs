//! Services métier. Toute lecture/écriture passe par [`Store`] :
//! validation, transaction, historique et index de recherche.

mod attachments;
mod board_items;
mod boards;
mod clients;
mod dashboard;
mod history;
mod notes;
mod projects;
mod reminders;
mod search;
mod settings;
mod steps;
mod task_query;
mod tasks;
mod taxonomy;
mod templates;
mod timer;

use rusqlite::{Connection, Transaction};

use crate::model::Origin;
use crate::paths::Paths;
use crate::{db, Result};

pub use board_items::{format_points, parse_points, BOARD_ITEM_KINDS};
pub use boards::POSTIT_COLORS;
pub use clients::ClientTasks;
pub use projects::PROJECT_STATUSES;
pub use settings::{McpPermission, McpSettings};
pub use steps::StepPatch;
pub use taxonomy::LabelKind;

/// Qui agit : l'utilisateur, Claude Code (avec le nom de l'outil MCP) ou le système.
#[derive(Debug, Clone)]
pub struct Actor {
    pub origin: Origin,
    pub tool: Option<String>,
}

impl Actor {
    pub fn user() -> Self {
        Actor { origin: Origin::User, tool: None }
    }
    pub fn claude(tool: &str) -> Self {
        Actor { origin: Origin::Claude, tool: Some(tool.to_string()) }
    }
    pub fn system() -> Self {
        Actor { origin: Origin::System, tool: None }
    }
}

pub struct Store {
    conn: Connection,
    paths: Paths,
    actor: Actor,
}

impl Store {
    pub fn open(paths: Paths) -> Result<Self> {
        paths.ensure()?;
        let conn = db::open(&paths.db())?;
        Ok(Store { conn, paths, actor: Actor::user() })
    }

    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    pub fn set_actor(&mut self, actor: Actor) {
        self.actor = actor;
    }

    pub fn actor(&self) -> &Actor {
        &self.actor
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    /// Exécute `f` dans une transaction immédiate (verrou d'écriture pris d'emblée,
    /// ce qui évite les conflits entre l'interface et le serveur MCP).
    pub(crate) fn write<T>(&mut self, f: impl FnOnce(&Transaction, &Actor) -> Result<T>) -> Result<T> {
        let tx = self.conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let out = f(&tx, &self.actor)?;
        tx.commit()?;
        Ok(out)
    }

    /// Compteur SQLite qui change quand un autre processus (ex. MCP) modifie la base.
    pub fn data_version(&self) -> i64 {
        self.conn.query_row("PRAGMA data_version", [], |r| r.get(0)).unwrap_or(0)
    }

    pub fn integrity_check(&self) -> Result<Vec<String>> {
        db::integrity_check(&self.conn)
    }

    /// Point de contrôle WAL (fermeture propre, avant sauvegarde).
    pub fn checkpoint(&self) -> Result<()> {
        self.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    }
}

/// Reconstruit l'index plein texte (après restauration ou import massif).
pub fn rebuild_search(conn: &Connection) -> Result<()> {
    search::rebuild_all(conn)
}

pub(crate) fn opt_str(s: Option<String>) -> Option<String> {
    s.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

pub(crate) fn check_color(c: &str, default: &str) -> String {
    let c = c.trim();
    let ok = c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|ch| ch.is_ascii_hexdigit());
    if ok {
        c.to_lowercase()
    } else {
        default.to_string()
    }
}

#[cfg(test)]
pub(crate) mod testutil {
    use super::*;

    pub fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(Paths::at(dir.path())).unwrap();
        (dir, store)
    }
}
