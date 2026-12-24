//! Raccourcis clavier globaux (actifs depuis n'importe quelle application).
//! À enregistrer sur le thread principal ; les événements arrivent sur ce
//! thread pendant la boucle d'événements : passer par `slint::invoke_from_event_loop`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    QuickAdd,
    ToggleFloating,
}

pub const DEFAULT_QUICK_ADD: &str = "Ctrl+Alt+N";
pub const DEFAULT_TOGGLE_FLOATING: &str = "Ctrl+Alt+Space";

#[cfg(windows)]
mod imp {
    use super::HotkeyAction;
    use global_hotkey::hotkey::HotKey;
    use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

    pub struct Hotkeys {
        manager: GlobalHotKeyManager,
        registered: Vec<HotKey>,
    }

    /// « Ctrl+Alt+N » → format attendu par global-hotkey (« control+alt+KeyN »).
    pub fn parse(spec: &str) -> Result<HotKey, String> {
        let mut parts = Vec::new();
        for p in spec.split('+').map(str::trim).filter(|p| !p.is_empty()) {
            let token = match p.to_lowercase().as_str() {
                "ctrl" | "control" => "control".to_string(),
                "alt" => "alt".to_string(),
                "shift" | "maj" => "shift".to_string(),
                "win" | "super" | "meta" => "super".to_string(),
                "space" | "espace" => "Space".to_string(),
                k if k.len() == 1 && k.chars().all(|c| c.is_ascii_alphabetic()) => format!("Key{}", k.to_uppercase()),
                k if k.len() == 1 && k.chars().all(|c| c.is_ascii_digit()) => format!("Digit{k}"),
                k if k.starts_with('f') && k[1..].parse::<u8>().is_ok() => k.to_uppercase(),
                _ => p.to_string(),
            };
            parts.push(token);
        }
        parts.join("+").parse::<HotKey>().map_err(|e| format!("raccourci invalide « {spec} » : {e}"))
    }

    pub fn register(
        bindings: &[(HotkeyAction, String)],
        on_event: impl Fn(HotkeyAction) + Send + Sync + 'static,
    ) -> Result<Hotkeys, String> {
        let manager = GlobalHotKeyManager::new().map_err(|e| e.to_string())?;
        let mut map = Vec::new();
        let mut registered = Vec::new();
        let mut errors = Vec::new();
        for (action, spec) in bindings {
            match parse(spec) {
                Ok(hk) => match manager.register(hk) {
                    Ok(()) => {
                        map.push((hk.id(), *action));
                        registered.push(hk);
                    }
                    Err(e) => errors.push(format!("{spec} : {e}")),
                },
                Err(e) => errors.push(e),
            }
        }
        GlobalHotKeyEvent::set_event_handler(Some(move |ev: GlobalHotKeyEvent| {
            if ev.state == HotKeyState::Pressed {
                if let Some((_, a)) = map.iter().find(|(id, _)| *id == ev.id) {
                    on_event(*a);
                }
            }
        }));
        if registered.is_empty() && !errors.is_empty() {
            return Err(errors.join(" ; "));
        }
        Ok(Hotkeys { manager, registered })
    }

    impl Drop for Hotkeys {
        fn drop(&mut self) {
            let _ = self.manager.unregister_all(&self.registered);
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::HotkeyAction;
    pub struct Hotkeys;
    pub fn register(
        _b: &[(HotkeyAction, String)],
        _on_event: impl Fn(HotkeyAction) + Send + Sync + 'static,
    ) -> Result<Hotkeys, String> {
        Err("raccourcis globaux non pris en charge sur ce système".into())
    }
}

pub use imp::{register, Hotkeys};

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn specs_are_parsed() {
        assert!(super::imp::parse("Ctrl+Alt+N").is_ok());
        assert!(super::imp::parse("Ctrl+Shift+Space").is_ok());
        assert!(super::imp::parse("Ctrl+Alt+F5").is_ok());
        assert!(super::imp::parse("Ctrl+Alt+???").is_err());
    }
}
