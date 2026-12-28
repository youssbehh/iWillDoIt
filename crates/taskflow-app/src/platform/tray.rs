//! Icône de la zone de notification : l'application reste active (rappels,
//! raccourcis) quand la fenêtre principale est fermée.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Open,
    QuickAdd,
    Floating,
    Quit,
}

/// Icône 32×32 générée (carré arrondi indigo avec coche blanche).
pub fn icon_rgba() -> (Vec<u8>, u32, u32) {
    let n = 32u32;
    let mut px = vec![0u8; (n * n * 4) as usize];
    for y in 0..n {
        for x in 0..n {
            let i = ((y * n + x) * 4) as usize;
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let r = 7.0f32;
            let cx = fx.clamp(r, n as f32 - r);
            let cy = fy.clamp(r, n as f32 - r);
            let inside = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt() <= r;
            if !inside {
                continue;
            }
            let on_check = {
                let d1 = ((fx - 8.0) - (fy - 16.0)).abs() / 1.414;
                let seg1 = fx >= 8.0 && fx <= 14.0 && d1 < 2.2;
                let d2 = ((fx - 14.0) + (fy - 22.0)).abs() / 1.414;
                let seg2 = fx >= 13.0 && fx <= 24.5 && d2 < 2.2;
                seg1 || seg2
            };
            let c = if on_check { [255, 255, 255, 255] } else { [79, 70, 229, 255] };
            px[i..i + 4].copy_from_slice(&c);
        }
    }
    (px, n, n)
}

#[cfg(windows)]
mod imp {
    use super::{icon_rgba, TrayAction};
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

    pub struct Tray {
        _icon: TrayIcon,
    }

    /// À créer sur le thread principal. `on_event` est appelé sur ce thread.
    pub fn create(on_event: impl Fn(TrayAction) + Send + Sync + Clone + 'static) -> Result<Tray, String> {
        let open = MenuItem::new("Ouvrir iWillDoIt", true, None);
        let add = MenuItem::new("Nouvelle tâche…", true, None);
        let float = MenuItem::new("Fenêtre flottante", true, None);
        let quit = MenuItem::new("Quitter", true, None);
        let menu = Menu::new();
        menu.append_items(&[&open, &add, &float, &PredefinedMenuItem::separator(), &quit])
            .map_err(|e| e.to_string())?;
        let ids = [
            (open.id().clone(), TrayAction::Open),
            (add.id().clone(), TrayAction::QuickAdd),
            (float.id().clone(), TrayAction::Floating),
            (quit.id().clone(), TrayAction::Quit),
        ];
        let (rgba, w, h) = icon_rgba();
        let icon = tray_icon::Icon::from_rgba(rgba, w, h).map_err(|e| e.to_string())?;
        let tray = TrayIconBuilder::new()
            .with_tooltip("iWillDoIt")
            .with_icon(icon)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .map_err(|e| e.to_string())?;
        let cb = on_event.clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |ev: MenuEvent| {
            if let Some((_, a)) = ids.iter().find(|(id, _)| *id == ev.id) {
                cb(*a);
            }
        })));
        TrayIconEvent::set_event_handler(Some(move |ev: TrayIconEvent| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                on_event(TrayAction::Open);
            }
        }));
        Ok(Tray { _icon: tray })
    }
}

#[cfg(not(windows))]
mod imp {
    use super::TrayAction;
    pub struct Tray;
    pub fn create(_on_event: impl Fn(TrayAction) + Send + Sync + Clone + 'static) -> Result<Tray, String> {
        Err("zone de notification non prise en charge".into())
    }
}

pub use imp::{create, Tray};
