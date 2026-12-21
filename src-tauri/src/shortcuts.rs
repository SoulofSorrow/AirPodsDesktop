//! Global keyboard shortcuts for the popup and quick connect.

use apd_core::shortcut::normalize;
use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_global_shortcut::{Builder, GlobalShortcutExt, Shortcut, ShortcutState};

use crate::state::AppState;
use crate::{popup, quick_connect};

fn parse(text: &str) -> Option<Shortcut> {
    if text.is_empty() {
        return None;
    }
    match text.parse::<Shortcut>() {
        Ok(shortcut) => Some(shortcut),
        Err(error) => {
            log::warn!("Shortcut {text} cannot be read: {error}");
            None
        }
    }
}

pub fn plugin() -> TauriPlugin<Wry> {
    Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            let state = app.state::<AppState>();
            let settings = state.settings();
            if parse(&settings.shortcut_popup).as_ref() == Some(shortcut) {
                popup::toggle(app);
            } else if parse(&settings.shortcut_connect).as_ref() == Some(shortcut) {
                state.quick_connect.send(quick_connect::Message::Shortcut);
            }
        })
        .build()
}

/// Registers exactly these shortcuts (empty means none). On failure, e.g. when another app owns
/// a shortcut, nothing of the new set stays registered and the error names the shortcut.
pub fn register(app: &AppHandle, shortcuts: &[&str]) -> Result<(), String> {
    let manager = app.global_shortcut();
    manager.unregister_all().map_err(|error| format!("cannot release the shortcuts: {error}"))?;
    for text in shortcuts.iter().filter(|text| !text.is_empty()) {
        let shortcut = parse(text).ok_or_else(|| format!("{text} is not a valid shortcut"))?;
        if let Err(error) = manager.register(shortcut) {
            let _ = manager.unregister_all();
            return Err(format!("{text} cannot be used, it may belong to another app: {error}"));
        }
    }
    Ok(())
}

/// Normalizes both shortcuts as the settings will store them; errors name the invalid one.
pub fn normalized(popup: &str, connect: &str) -> Result<(String, String), String> {
    let popup = normalize(popup).ok_or_else(|| format!("{popup} is not a valid shortcut"))?;
    let connect = normalize(connect).ok_or_else(|| format!("{connect} is not a valid shortcut"))?;
    if !popup.is_empty() && popup == connect {
        return Err(format!("{popup} is used twice"));
    }
    Ok((popup, connect))
}
