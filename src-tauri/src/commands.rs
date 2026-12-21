//! Commands the frontend calls. Errors reach the frontend as text.

use apd_core::battery_history::History;
use apd_core::model::Model;
use apd_core::presentation::Presentation;
use apd_core::quick_connect::AudioDevice;
use apd_core::settings::Settings;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::runtime::Message;
use crate::state::{AppState, UpdateInfo};
use crate::{autostart, popup, quick_connect, settings_window, shortcuts, update};

type CommandResult<T> = Result<T, String>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: &'static str,
    repository: &'static str,
    locale: &'static str,
    locales: Vec<&'static str>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedDevice {
    address: u64,
    name: String,
    model: &'static str,
    connected: bool,
}

#[tauri::command]
pub fn get_presentation(state: State<'_, AppState>) -> Presentation {
    state.presentation()
}

#[tauri::command]
pub fn hide_popup(app: AppHandle) -> CommandResult<()> {
    popup::hide(&app).map_err(|error| error.to_string())
}

/// Async, so the command does not run on the main thread while the window is built.
#[tauri::command]
pub async fn open_settings(app: AppHandle, section: Option<String>) {
    settings_window::open(&app, section.as_deref());
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings()
}

fn apply_settings(app: &AppHandle, previous: &Settings, next: &Settings) -> CommandResult<()> {
    let state = app.state::<AppState>();
    state.runtime.send(Message::Settings(next.clone()));
    state.quick_connect.send(quick_connect::Message::Settings(next.clone()));
    if previous.taskbar_battery != next.taskbar_battery {
        state.taskbar.configure(app, next.taskbar_battery);
        state.taskbar.show(&state.presentation());
    }
    if previous.auto_run != next.auto_run {
        autostart::set(app, next.auto_run)?;
    }
    Ok(())
}

/// Saves everything but the binding, which only `bind_device` and `unbind_device` change.
#[tauri::command]
pub fn save_settings(app: AppHandle, state: State<'_, AppState>, settings: Settings) -> CommandResult<Settings> {
    let previous = state.settings();
    let (popup, connect) = shortcuts::normalized(&settings.shortcut_popup, &settings.shortcut_connect)?;
    if popup != previous.shortcut_popup || connect != previous.shortcut_connect {
        // Register first: a shortcut another app owns must not be saved as if it worked.
        if let Err(error) = shortcuts::register(&app, &[&popup, &connect]) {
            if let Err(restore) = shortcuts::register(&app, &[&previous.shortcut_popup, &previous.shortcut_connect]) {
                log::warn!("Restoring the shortcuts failed: {restore}");
            }
            return Err(error);
        }
    }
    let next = state.update_settings(&app, |current| {
        let address = current.device_address;
        *current = settings;
        current.device_address = address;
    })?;
    apply_settings(&app, &previous, &next)?;
    Ok(next)
}

#[tauri::command]
pub fn restore_defaults(app: AppHandle, state: State<'_, AppState>) -> CommandResult<Settings> {
    let previous = state.settings();
    shortcuts::register(&app, &[])?;
    let next = state.update_settings(&app, |current| {
        *current = Settings { device_address: current.device_address, ..Settings::default() };
    })?;
    apply_settings(&app, &previous, &next)?;
    Ok(next)
}

#[cfg(windows)]
fn paired_devices() -> CommandResult<Vec<PairedDevice>> {
    let devices = apd_windows::devices::supported_paired_devices().map_err(|error| error.to_string())?;
    Ok(devices
        .into_iter()
        .map(|device| PairedDevice {
            address: device.address,
            model: Model::from_id(device.product_id).name(),
            name: device.name,
            connected: device.connected,
        })
        .collect())
}

#[cfg(not(windows))]
fn paired_devices() -> CommandResult<Vec<PairedDevice>> {
    let _ = Model::Unknown;
    Ok(Vec::new())
}

/// Enumerating devices waits for Windows, so it runs off the main thread.
#[tauri::command]
pub async fn list_paired_devices() -> CommandResult<Vec<PairedDevice>> {
    tauri::async_runtime::spawn_blocking(paired_devices).await.map_err(|error| error.to_string())?
}

/// Battery levels of the last 24 hours and the estimated time left.
#[tauri::command]
pub fn get_battery_history(state: State<'_, AppState>) -> History {
    state.battery_history()
}

/// Paired Bluetooth audio devices for quick connect; enumeration waits for Windows.
#[tauri::command]
pub async fn list_audio_devices() -> CommandResult<Vec<AudioDevice>> {
    tauri::async_runtime::spawn_blocking(quick_connect::audio_devices).await.map_err(|error| error.to_string())?
}

/// Binds AirPods, or switches to other known AirPods. `name` may be empty for known ones.
#[tauri::command]
pub fn bind_device(app: AppHandle, state: State<'_, AppState>, address: u64, name: String) -> CommandResult<Settings> {
    bind(&app, &state, address, &name)
}

pub fn bind(app: &AppHandle, state: &AppState, address: u64, name: &str) -> CommandResult<Settings> {
    if address == 0 {
        return Err("invalid device address".into());
    }
    let next = state.update_settings(app, |settings| settings.bind(address, name))?;
    state.runtime.send(Message::Bind(address));
    Ok(next)
}

/// Removes AirPods from the list of known AirPods; the bound AirPods stay bound.
#[tauri::command]
pub fn forget_device(app: AppHandle, state: State<'_, AppState>, address: u64) -> CommandResult<Settings> {
    state.update_settings(&app, |settings| settings.forget(address))
}

#[tauri::command]
pub fn unbind_device(app: AppHandle, state: State<'_, AppState>) -> CommandResult<Settings> {
    let next = state.update_settings(&app, |settings| settings.device_address = 0)?;
    state.runtime.send(Message::Unbind);
    Ok(next)
}

#[tauri::command]
pub fn open_logs(app: AppHandle) -> CommandResult<()> {
    let directory = app.path().app_log_dir().map_err(|error| error.to_string())?;
    std::fs::create_dir_all(&directory).map_err(|error| format!("{}: {error}", directory.display()))?;
    app.opener().open_path(directory.to_string_lossy(), None::<&str>).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn app_info(state: State<'_, AppState>) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        repository: env!("CARGO_PKG_REPOSITORY"),
        locale: state.locale(),
        locales: crate::i18n::locales(),
    }
}

#[tauri::command]
pub fn get_update(state: State<'_, AppState>) -> Option<UpdateInfo> {
    state.update()
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> CommandResult<Option<UpdateInfo>> {
    let settings = app.state::<AppState>().settings();
    let result = tauri::async_runtime::spawn_blocking(move || update::check(&settings))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())?;
    update::apply(&app, result.clone());
    Ok(result)
}

#[tauri::command]
pub fn skip_update(app: AppHandle, state: State<'_, AppState>, version: String) -> CommandResult<()> {
    state.update_settings(&app, |settings| settings.skipped_version = version)?;
    update::apply(&app, None);
    Ok(())
}
