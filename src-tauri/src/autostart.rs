//! Starting with Windows, through the autostart plugin (a Run registry value).

use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

pub fn set(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let launcher = app.autolaunch();
    let result = if enabled { launcher.enable() } else { launcher.disable() };
    result.map_err(|error| format!("cannot change the autostart: {error}"))
}

/// Brings the registry in line with the settings, e.g. after the app was moved.
pub fn sync(app: &AppHandle, enabled: bool) {
    match app.autolaunch().is_enabled() {
        Ok(current) if current == enabled => {}
        Ok(_) => {
            if let Err(error) = set(app, enabled) {
                log::warn!("{error}");
            }
        }
        Err(error) => log::warn!("Reading the autostart failed: {error}"),
    }
}
