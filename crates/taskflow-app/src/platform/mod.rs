//! Intégrations système (Windows en priorité, repli neutre ailleurs) :
//! instance unique, raccourcis globaux, zone de notification, notifications,
//! démarrage automatique, presse-papiers et ouverture de fichiers.

pub mod autostart;
pub mod clipboard;
pub mod hotkeys;
pub mod instance;
pub mod notify;
pub mod open;
pub mod tray;
