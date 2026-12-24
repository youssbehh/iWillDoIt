//! Notifications système (toasts Windows) envoyées par PowerShell, sans
//! dépendance lourde. Lancées depuis un thread dédié pour ne jamais bloquer
//! l'interface.

pub fn show(title: &str, body: &str) {
    let (title, body) = (title.to_string(), body.to_string());
    std::thread::spawn(move || {
        if let Err(e) = send(&title, &body) {
            eprintln!("notification impossible : {e}");
        }
    });
}

#[cfg(windows)]
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

#[cfg(windows)]
fn send(title: &str, body: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let xml = format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        xml_escape(title),
        xml_escape(body)
    );
    let script = concat!(
        r"$x = $env:TASKFLOW_TOAST;",
        r"[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null;",
        r"[Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null;",
        r"$d = New-Object Windows.Data.Xml.Dom.XmlDocument; $d.LoadXml($x);",
        r"$id = '{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe';",
        r"[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($id).Show((New-Object Windows.UI.Notifications.ToastNotification $d))"
    );
    std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
        .env("TASKFLOW_TOAST", xml)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| e.to_string())
        .and_then(|s| if s.success() { Ok(()) } else { Err(format!("powershell a échoué ({s})")) })
}

#[cfg(not(windows))]
fn send(title: &str, body: &str) -> Result<(), String> {
    std::process::Command::new("notify-send").arg(title).arg(body).spawn().map(|_| ()).map_err(|e| e.to_string())
}
