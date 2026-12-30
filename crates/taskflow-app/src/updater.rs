//! Mises à jour depuis les « releases » GitHub du projet. Seul échange réseau de
//! l'application : une requête vers api.github.com, à la demande, ou au démarrage
//! puis toutes les 3 heures tant que l'option (active par défaut) n'est pas coupée. Le téléchargement et le remplacement des exécutables
//! passent par PowerShell (aucune bibliothèque réseau embarquée).

use std::path::PathBuf;

use slint::ComponentHandle;
use taskflow_core::APP_VERSION;

use crate::app::{with_app, App};
use crate::Api;

pub const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");

/// Dépôt GitHub officiel des versions publiées.
pub const REPO: &str = "youssbehh/iWillDoIt";

/// Délai entre deux vérifications automatiques pendant que l'application reste ouverte.
pub const CHECK_EVERY: std::time::Duration = std::time::Duration::from_secs(3 * 60 * 60);

/// Vérification automatique : active tant que la personne ne l'a pas coupée.
pub fn auto_enabled(app: &App) -> bool {
    app.store().setting_bool("update.auto", true)
}

/// Démarre la vérification automatique : 15 secondes après le lancement, puis toutes les 3 heures.
pub fn start_auto_check() -> [slint::Timer; 2] {
    let first = slint::Timer::default();
    first.start(slint::TimerMode::SingleShot, std::time::Duration::from_secs(15), auto_check);
    let every = slint::Timer::default();
    every.start(slint::TimerMode::Repeated, CHECK_EVERY, auto_check);
    [first, every]
}

fn auto_check() {
    with_app(|app| {
        if auto_enabled(app) {
            check(app, true);
        }
    });
}

#[derive(Debug, Clone)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub asset_url: String,
}

/// « v1.2.10 » → (1, 2, 10) ; les suffixes sont ignorés.
pub fn parse_version(v: &str) -> (u64, u64, u64) {
    let mut it = v.trim().trim_start_matches(['v', 'V']).split(['.', '-', '+']).map(|p| p.parse::<u64>().unwrap_or(0));
    (it.next().unwrap_or(0), it.next().unwrap_or(0), it.next().unwrap_or(0))
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    parse_version(candidate) > parse_version(current)
}

fn valid_repo(repo: &str) -> bool {
    let mut parts = repo.split('/');
    let ok = |s: Option<&str>| s.is_some_and(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)));
    ok(parts.next()) && ok(parts.next()) && parts.next().is_none()
}

#[cfg(windows)]
fn powershell(script: &str, env: &[(&str, &str)]) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script]).creation_flags(0x0800_0000);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or("échec").to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

#[cfg(not(windows))]
fn powershell(_script: &str, _env: &[(&str, &str)]) -> Result<String, String> {
    Err("mise à jour automatique disponible sous Windows uniquement".into())
}

/// Dernière version publiée (appel réseau : à lancer hors du thread de l'interface).
pub fn fetch_latest(repo: &str) -> Result<Release, String> {
    if !valid_repo(repo) {
        return Err("dépôt GitHub invalide (format attendu : propriétaire/projet)".into());
    }
    let json = powershell(
        "[Console]::OutputEncoding = [Text.Encoding]::UTF8; \
         $r = Invoke-RestMethod -UseBasicParsing -Headers @{ 'User-Agent' = 'iWillDoIt-updater'; 'Accept' = 'application/vnd.github+json' } \
              -Uri (\"https://api.github.com/repos/\" + $env:TF_REPO + \"/releases/latest\"); \
         $r | ConvertTo-Json -Depth 6 -Compress",
        &[("TF_REPO", repo)],
    )?;
    let v: serde_json::Value = serde_json::from_str(json.trim()).map_err(|_| "réponse de GitHub illisible".to_string())?;
    let version = v["tag_name"].as_str().ok_or("aucune version publiée")?.to_string();
    let asset_url = v["assets"]
        .as_array()
        .and_then(|a| {
            a.iter().find(|x| x["name"].as_str().is_some_and(|n| n.to_lowercase().ends_with(".zip") && n.to_lowercase().contains("windows")))
        })
        .and_then(|x| x["browser_download_url"].as_str())
        .unwrap_or_default()
        .to_string();
    Ok(Release { version, notes: v["body"].as_str().unwrap_or_default().to_string(), asset_url })
}

fn install_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(PathBuf::from)
}

/// Télécharge l'archive, puis lance un script qui attend la fermeture de iWillDoIt,
/// remplace les exécutables (les anciens sont renommés « .old ») et relance l'application.
pub fn download_and_schedule(rel: &Release) -> Result<(), String> {
    if !rel.asset_url.starts_with("https://github.com/") && !rel.asset_url.starts_with("https://objects.githubusercontent.com/") {
        return Err("aucune archive Windows dans cette version".into());
    }
    let dir = install_dir().ok_or("dossier d'installation introuvable")?;
    let work = std::env::temp_dir().join(format!("taskflow-update-{}", uuid_like()));
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let zip = work.join("update.zip");
    powershell(
        "Invoke-WebRequest -UseBasicParsing -Headers @{ 'User-Agent' = 'iWillDoIt-updater' } -Uri $env:TF_URL -OutFile $env:TF_ZIP; \
         Expand-Archive -Force -Path $env:TF_ZIP -DestinationPath $env:TF_OUT",
        &[
            ("TF_URL", &rel.asset_url),
            ("TF_ZIP", &zip.display().to_string()),
            ("TF_OUT", &work.join("new").display().to_string()),
        ],
    )?;
    let new_exe = find_file(&work.join("new"), "iWillDoIt.exe").ok_or("iWillDoIt.exe absent de l'archive")?;
    let src = new_exe.parent().ok_or("archive invalide")?.to_path_buf();
    let script = work.join("apply.ps1");
    let body = format!(
        "$ErrorActionPreference = 'Stop'\n\
         $src = '{src}'\n$dst = '{dst}'\n\
         Wait-Process -Id {pid} -Timeout 60 -ErrorAction SilentlyContinue\n\
         foreach ($f in @('iWillDoIt.exe', 'iwilldoit-mcp.exe')) {{\n\
           if (Test-Path \"$src\\$f\") {{\n\
             Remove-Item \"$dst\\$f.old\" -Force -ErrorAction SilentlyContinue\n\
             if (Test-Path \"$dst\\$f\") {{ Rename-Item \"$dst\\$f\" \"$f.old\" }}\n\
             Copy-Item \"$src\\$f\" \"$dst\\$f\"\n\
           }}\n\
         }}\n\
         if (Test-Path \"$src\\docs\") {{ Copy-Item \"$src\\docs\\*\" \"$dst\\docs\" -Force -ErrorAction SilentlyContinue }}\n\
         Start-Process \"$dst\\iWillDoIt.exe\" -ArgumentList '--updated'\n",
        src = src.display().to_string().replace('\'', "''"),
        dst = dir.display().to_string().replace('\'', "''"),
        pid = std::process::id()
    );
    std::fs::write(&script, body).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&script)
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn uuid_like() -> String {
    format!("{}-{}", std::process::id(), chrono::Utc::now().timestamp_millis())
}

fn find_file(dir: &std::path::Path, name: &str) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(f) = find_file(&p, name) {
                return Some(f);
            }
        } else if p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name)) {
            return Some(p);
        }
    }
    None
}

/// Lance la vérification en arrière-plan puis met l'interface à jour.
pub fn check(app: &App, silent: bool) {
    let ui = app.ui();
    let api = ui.global::<Api>();
    if !silent {
        api.set_update_status(crate::i18n::tr("Recherche d'une mise à jour…").into());
    }
    std::thread::spawn(move || {
        let result = fetch_latest(REPO);
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|app| {
                let ui = app.ui();
                let api = ui.global::<Api>();
                match result {
                    Ok(rel) if is_newer(&rel.version, APP_VERSION) => {
                        let already_known = app.update.borrow().as_ref().is_some_and(|r| r.version == rel.version);
                        api.set_update_status(crate::i18n::tr(&format!("Nouvelle version {} disponible.", rel.version)).into());
                        api.set_update_notes(rel.notes.trim().to_string().into());
                        api.set_update_version(rel.version.clone().into());
                        api.set_update_available(true);
                        if !already_known {
                            api.set_update_dismissed(false);
                            if silent {
                                let body = crate::i18n::tr(&format!("La version {} est prête : ouvrez iWillDoIt pour l'installer.", rel.version));
                                crate::platform::notify::show(&crate::i18n::tr("iWillDoIt — mise à jour disponible"), &body);
                            }
                        }
                        *app.update.borrow_mut() = Some(rel);
                    }
                    Ok(rel) => {
                        api.set_update_status(crate::i18n::tr(&format!("Vous avez la dernière version ({}).", rel.version.trim_start_matches('v'))).into());
                        api.set_update_available(false);
                    }
                    Err(e) if silent => eprintln!("vérification des mises à jour impossible : {e}"),
                    Err(e) => api.set_update_status(crate::i18n::tr(&format!("Vérification impossible : {e}")).into()),
                }
            })
        });
    });
}

pub fn install(app: &App) {
    let Some(rel) = app.update.borrow().clone() else { return };
    app.ui().global::<Api>().set_update_status(crate::i18n::tr(&format!("Téléchargement de {}…", rel.version)).into());
    std::thread::spawn(move || {
        let result = download_and_schedule(&rel);
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|app| match result {
                Ok(()) => {
                    app.store().checkpoint().ok();
                    slint::quit_event_loop().ok();
                }
                Err(e) => app.ui().global::<Api>().set_update_status(crate::i18n::tr(&format!("Mise à jour impossible : {e}")).into()),
            })
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_numerically() {
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(is_newer("1.0.0", "0.99.0"));
        assert!(!is_newer("v0.2.0", "0.2.0"));
        assert!(!is_newer("0.1.9", "0.2.0"));
    }

    #[test]
    fn repo_names_are_checked() {
        assert!(valid_repo("owner/project"));
        assert!(!valid_repo("owner"));
        assert!(!valid_repo("a/b/c"));
        assert!(!valid_repo("a/b;rm"));
    }

    #[test]
    fn changelog_is_bundled() {
        assert!(CHANGELOG.contains("0.2.0"));
    }
}
