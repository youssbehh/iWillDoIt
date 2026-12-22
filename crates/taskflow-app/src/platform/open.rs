//! Ouverture d'une pièce jointe avec le logiciel associé — uniquement sur
//! action explicite de l'utilisateur. Les types exécutables ne sont jamais
//! lancés : on affiche le fichier dans l'Explorateur à la place.

use std::path::Path;

const EXECUTABLE: &[&str] = &[
    "exe", "com", "bat", "cmd", "ps1", "psm1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "msi", "msp", "scr", "lnk",
    "hta", "cpl", "jar", "reg", "pif", "appx", "msix", "application", "gadget", "dll", "sys",
];

pub fn is_executable(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| EXECUTABLE.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

/// Retourne `false` si le fichier a seulement été montré (type exécutable).
pub fn open_file(path: &Path) -> std::io::Result<bool> {
    if !path.exists() {
        return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "fichier introuvable"));
    }
    if is_executable(path) {
        reveal(path)?;
        return Ok(false);
    }
    shell_open(path)?;
    Ok(true)
}

#[cfg(windows)]
fn shell_open(path: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let file: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let verb: Vec<u16> = "open\0".encode_utf16().collect();
    let r = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
    if (r as isize) <= 32 {
        return Err(std::io::Error::other("aucune application associée à ce type de fichier"));
    }
    Ok(())
}

#[cfg(not(windows))]
fn shell_open(path: &Path) -> std::io::Result<()> {
    let cmd = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    std::process::Command::new(cmd).arg(path).spawn().map(|_| ())
}

/// Affiche le fichier sélectionné dans l'Explorateur.
pub fn reveal(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe").arg(format!("/select,{}", path.display())).spawn().map(|_| ())
    }
    #[cfg(not(windows))]
    {
        shell_open(path.parent().unwrap_or(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn executables_are_detected() {
        assert!(is_executable(Path::new("x/setup.EXE")));
        assert!(is_executable(Path::new("run.ps1")));
        assert!(!is_executable(Path::new("photo.png")));
        assert!(!is_executable(Path::new("rapport.pdf")));
    }
}
