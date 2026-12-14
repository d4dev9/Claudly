use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TrayAction {
    Show,
    Quit,
}

pub(crate) struct TrayHandle {
    _tray: Option<TrayIcon>,
    show_id: MenuId,
    quit_id: MenuId,
    show_item: Option<MenuItem>,
    quit_item: Option<MenuItem>,
}

impl TrayHandle {
    pub(crate) fn set_language(&self, is_es: bool) {
        let (show_label, quit_label) = if is_es { ("Mostrar", "Salir") } else { ("Show", "Quit") };
        if let Some(item) = &self.show_item {
            item.set_text(show_label);
        }
        if let Some(item) = &self.quit_item {
            item.set_text(quit_label);
        }
    }

    pub(crate) fn poll(&self) -> Option<TrayAction> {
        let mut action = None;
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == self.quit_id {
                return Some(TrayAction::Quit);
            } else if ev.id == self.show_id {
                action = Some(TrayAction::Show);
            }
        }
        loop {
            match TrayIconEvent::receiver().try_recv() {
                Ok(TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }) => {
                    action = Some(TrayAction::Show);
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
        action
    }
}

pub(crate) fn app_icon_rgba() -> Vec<u8> {
    include_bytes!("../../assets/app-icon-64.rgba").to_vec()
}

pub(crate) fn build_tray(is_es: bool) -> TrayHandle {
    if std::env::var_os("CLAUDLY_NO_TRAY").is_some() {
        return TrayHandle {
            _tray: None,
            show_id: MenuId::new("mostrar"),
            quit_id: MenuId::new("salir"),
            show_item: None,
            quit_item: None,
        };
    }
    let (show_label, quit_label) = if is_es { ("Mostrar", "Salir") } else { ("Show", "Quit") };
    let show = MenuItem::new(show_label, true, None);
    let quit = MenuItem::new(quit_label, true, None);
    let show_id = show.id().clone();
    let quit_id = quit.id().clone();
    let menu = Menu::new();
    if let Err(e) = menu.append(&show).and_then(|_| menu.append(&quit)) {
        crate::infra::log::warn(&format!("sin menú de bandeja: {e}"));
        return TrayHandle {
            _tray: None,
            show_id,
            quit_id,
            show_item: None,
            quit_item: None,
        };
    }
    let icon = match Icon::from_rgba(app_icon_rgba(), 64, 64) {
        Ok(i) => i,
        Err(e) => {
            crate::infra::log::warn(&format!("sin icono de bandeja: {e}"));
            return TrayHandle {
                _tray: None,
                show_id,
                quit_id,
                show_item: None,
                quit_item: None,
            };
        }
    };
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Claudly")
        .with_icon(icon)
        .build()
        .map_err(|e| crate::infra::log::warn(&format!("sin icono de bandeja: {e}")))
        .ok();
    TrayHandle {
        _tray: tray,
        show_id,
        quit_id,
        show_item: Some(show),
        quit_item: Some(quit),
    }
}
