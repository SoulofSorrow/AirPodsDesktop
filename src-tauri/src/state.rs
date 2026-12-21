//! State shared by the commands, the tray and the device runtime.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use apd_core::battery_history::{BatteryHistory, History};
use apd_core::presentation::Presentation;
use apd_core::settings::Settings;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::runtime::Runtime;
use crate::taskbar::Taskbar;
use crate::{quick_connect, tray};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub url: String,
    pub notes: String,
    pub prerelease: bool,
}

pub struct AppState {
    settings_path: PathBuf,
    settings: Mutex<Settings>,
    presentation: Mutex<Presentation>,
    battery_history: Mutex<BatteryHistory>,
    update: Mutex<Option<UpdateInfo>>,
    pub runtime: Runtime,
    pub quick_connect: quick_connect::Handle,
    pub taskbar: Taskbar,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl AppState {
    pub fn new(
        settings_path: PathBuf,
        settings: Settings,
        runtime: Runtime,
        quick_connect: quick_connect::Handle,
    ) -> Self {
        Self {
            settings_path,
            settings: Mutex::new(settings),
            presentation: Mutex::new(Presentation::default()),
            battery_history: Mutex::new(BatteryHistory::default()),
            update: Mutex::new(None),
            runtime,
            quick_connect,
            taskbar: Taskbar::default(),
        }
    }

    pub fn settings(&self) -> Settings {
        lock(&self.settings).clone()
    }

    /// Changes, saves and announces the settings. Nothing changes when saving fails.
    pub fn update_settings(&self, app: &AppHandle, change: impl FnOnce(&mut Settings)) -> Result<Settings, String> {
        let next = {
            let mut settings = lock(&self.settings);
            let mut next = settings.clone();
            change(&mut next);
            let next = next.sanitized();
            next.save(&self.settings_path).map_err(|error| error.to_string())?;
            *settings = next.clone();
            next
        };
        if let Err(error) = app.emit("settings-changed", &next) {
            log::warn!("Announcing the settings failed: {error}");
        }
        tray::rebuild_menu(app);
        tray::refresh(app);
        Ok(next)
    }

    pub fn presentation(&self) -> Presentation {
        lock(&self.presentation).clone()
    }

    pub fn set_presentation(&self, presentation: Presentation) {
        *lock(&self.presentation) = presentation;
    }

    pub fn record_battery(&self, presentation: &Presentation) {
        lock(&self.battery_history).record(presentation, std::time::SystemTime::now());
    }

    pub fn clear_battery_history(&self) {
        lock(&self.battery_history).clear();
    }

    pub fn battery_history(&self) -> History {
        lock(&self.battery_history).history()
    }

    pub fn update(&self) -> Option<UpdateInfo> {
        lock(&self.update).clone()
    }

    pub fn set_update(&self, update: Option<UpdateInfo>) {
        *lock(&self.update) = update;
    }

    /// The locale in use, e.g. `de_DE`.
    pub fn locale(&self) -> &'static str {
        crate::i18n::current(&lock(&self.settings).language_locale)
    }
}
