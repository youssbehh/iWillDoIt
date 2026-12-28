//! Démarrage automatique avec Windows (clé Run de l'utilisateur, sans droits admin).

#[cfg(windows)]
mod imp {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    const NAME: &str = "iWillDoIt";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    pub fn is_enabled() -> bool {
        Command::new("reg")
            .args(["query", KEY, "/v", NAME])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    /// L'application s'appelait « TaskFlow » : reprend son démarrage automatique sous le nouveau nom.
    pub fn migrate_legacy() {
        let old = Command::new("reg")
            .args(["query", KEY, "/v", "TaskFlow"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if old {
            let _ = Command::new("reg").args(["delete", KEY, "/v", "TaskFlow", "/f"]).creation_flags(CREATE_NO_WINDOW).output();
            let _ = set(true);
        }
    }

    pub fn set(enabled: bool) -> Result<(), String> {
        let out = if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let value = format!("\"{}\" --background", exe.display());
            Command::new("reg")
                .args(["add", KEY, "/v", NAME, "/t", "REG_SZ", "/d", &value, "/f"])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
        } else {
            if !is_enabled() {
                return Ok(());
            }
            Command::new("reg").args(["delete", KEY, "/v", NAME, "/f"]).creation_flags(CREATE_NO_WINDOW).output()
        }
        .map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn is_enabled() -> bool {
        false
    }
    pub fn set(_enabled: bool) -> Result<(), String> {
        Err("démarrage automatique non pris en charge sur ce système".into())
    }
    pub fn migrate_legacy() {}
}

pub use imp::{is_enabled, migrate_legacy, set};
