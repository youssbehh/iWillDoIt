//! Cœur de iWillDoIt : modèle, accès SQLite, stockage des fichiers,
//! sauvegardes et partage. L'interface graphique et le serveur MCP
//! passent tous deux par [`Store`] : aucune requête SQL ailleurs.

pub mod backup;
pub mod db;
pub mod error;
pub mod model;
pub mod paths;
pub mod share;
pub mod storage;
pub mod store;
pub mod time;

pub use error::{Error, Result};
pub use model::*;
pub use paths::Paths;
pub use store::{Actor, Store};

/// Nom affiché de l'application. Le changer ici suffit pour l'interface,
/// les dossiers de données et le serveur MCP.
pub const APP_NAME: &str = "iWillDoIt";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
