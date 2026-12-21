//! AirPodsDesktop: battery popup, tray and ear detection for AirPods on Windows.

mod autostart;
mod battery_icon;
mod commands;
mod i18n;
mod notify;
mod popup;
mod quick_connect;
mod runtime;
mod settings_window;
mod shortcuts;
mod state;
mod taskbar;
mod tray;
mod update;

use std::path::Path;

use apd_core::presentation::Presentation;
use apd_core::settings::Settings;
use tauri::{AppHandle, Emitter, Manager, RunEvent};
use tauri_plugin_log::{RotationStrategy, Target, TargetKind};

use crate::runtime::{Message, Runtime};
use crate::state::AppState;

const LOG_FILE_SIZE: u128 = 5 * 1024 * 1024;

/// Stores, announces and shows a new presentation. Called by the device runtime.
pub(crate) fn publish(app: &AppHandle, presentation: Presentation) {
    let state = app.state::<AppState>();
    if state.presentation() == presentation {
        return;
    }
    state.set_presentation(presentation.clone());
    state.taskbar.show(&presentation);
    if let Err(error) = app.emit("presentation", presentation) {
        log::warn!("Announcing the presentation failed: {error}");
    }
    tray::refresh(app);
}

pub(crate) fn quit(app: &AppHandle) {
    let state = app.state::<AppState>();
    state.runtime.send(Message::Quit);
    state.quick_connect.send(quick_connect::Message::Quit);
    state.taskbar.stop();
    app.exit(0);
}

#[cfg(windows)]
fn legacy_settings() -> Option<Settings> {
    let values = apd_windows::legacy::read()?;
    log::info!("Taking over the settings of the previous version.");
    Some(Settings::from_legacy(|key| values.get(key).cloned()))
}

#[cfg(not(windows))]
fn legacy_settings() -> Option<Settings> {
    None
}

/// Loads the settings. A broken file is kept as `.broken` and replaced by defaults.
fn load_settings(path: &Path) -> (Settings, bool) {
    match Settings::load(path) {
        Ok(Some(settings)) => (settings, false),
        Ok(None) => {
            let settings = legacy_settings().unwrap_or_default();
            if let Err(error) = settings.save(path) {
                log::error!("Saving the settings failed: {error}");
            }
            (settings, true)
        }
        Err(error) => {
            log::error!("{error}");
            let backup = path.with_extension("json.broken");
            if let Err(error) = std::fs::rename(path, &backup) {
                log::error!("Keeping the broken settings failed: {error}");
            }
            (Settings::default(), true)
        }
    }
}

fn setup(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    log::info!("AirPodsDesktop {} starting.", env!("CARGO_PKG_VERSION"));
    let path = app.path().app_config_dir()?.join("settings.json");
    let (settings, first_start) = load_settings(&path);

    let (runtime, receiver) = Runtime::channel();
    let (quick_connect, quick_connect_receiver) = quick_connect::Handle::channel();
    app.manage(AppState::new(path, settings.clone(), runtime.clone(), quick_connect.clone()));
    tray::create(app)?;
    autostart::sync(app, settings.auto_run);
    app.state::<AppState>().taskbar.configure(app, settings.taskbar_battery);
    runtime::start(app.clone(), settings.clone(), runtime, receiver);
    quick_connect::start(app.clone(), settings.clone(), quick_connect, quick_connect_receiver);
    if let Err(error) = shortcuts::register(app, &[&settings.shortcut_popup, &settings.shortcut_connect]) {
        log::warn!("Registering the shortcuts failed: {error}");
    }
    update::schedule(app.clone());

    if first_start && settings.device_address == 0 {
        popup::show(app, true);
    }
    Ok(())
}

pub fn run() {
    let log = tauri_plugin_log::Builder::new()
        .targets([
            Target::new(TargetKind::Stdout),
            Target::new(TargetKind::LogDir { file_name: Some("AirPodsDesktop".into()) }),
        ])
        .level(log::LevelFilter::Info)
        .max_file_size(LOG_FILE_SIZE)
        .rotation_strategy(RotationStrategy::KeepSome(2))
        .build();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| popup::show(app, true)))
        .plugin(log)
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, None))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(shortcuts::plugin())
        .invoke_handler(tauri::generate_handler![
            commands::get_presentation,
            commands::hide_popup,
            commands::open_settings,
            commands::get_settings,
            commands::save_settings,
            commands::restore_defaults,
            commands::list_paired_devices,
            commands::list_audio_devices,
            commands::get_battery_history,
            commands::bind_device,
            commands::forget_device,
            commands::unbind_device,
            commands::open_logs,
            commands::app_info,
            commands::get_update,
            commands::check_update,
            commands::skip_update,
        ])
        .setup(|app| setup(app.handle()))
        .on_window_event(popup::on_window_event)
        .build(tauri::generate_context!());

    match app {
        // Closing the windows keeps the app in the tray; only "Quit" ends it.
        Ok(app) => app.run(|_, event| {
            if let RunEvent::ExitRequested { api, code: None, .. } = event {
                api.prevent_exit();
            }
        }),
        Err(error) => {
            eprintln!("AirPodsDesktop failed to start: {error}");
            std::process::exit(1);
        }
    }
}
