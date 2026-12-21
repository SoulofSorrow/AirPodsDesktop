//! User settings, stored as JSON in the application data directory.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub use crate::trackers::EarDetectionMode;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AppearanceMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TrayIconBattery {
    #[default]
    Disable,
    WhenLowBattery,
    Always,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TaskbarBattery {
    #[default]
    Disable,
    Text,
    Icon,
}

/// AirPods bound before, offered for switching.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownDevice {
    pub address: u64,
    pub name: String,
}

/// Most AirPods kept in [`Settings::known_devices`].
pub const MAX_KNOWN_DEVICES: usize = 8;

/// Lowest and highest RSSI floor the settings allow, in dBm.
pub const RSSI_MIN_RANGE: std::ops::RangeInclusive<i16> = -100..=-50;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Locale such as `de_DE`, or empty to follow Windows.
    pub language_locale: String,
    pub appearance_mode: AppearanceMode,
    pub auto_run: bool,
    /// Pause media when a pod comes out of an ear, resume when both are back in.
    pub automatic_ear_detection: bool,
    /// Show the battery popup when the case is opened.
    pub popup_on_lid_open: bool,
    /// Advertisements of unknown addresses below this RSSI are ignored.
    pub rssi_min: i16,
    /// Classic Bluetooth address of the bound device, 0 when none is bound.
    pub device_address: u64,
    pub tray_icon_battery: TrayIconBattery,
    /// A version the user chose to skip, e.g. `0.8.1`.
    pub skipped_version: String,
    /// Offer pre-releases as updates.
    pub include_prereleases: bool,
    /// A tray click connects the quick connect device when it is not connected.
    pub quick_connect: bool,
    /// Connect the quick connect device when another app starts playing audio.
    pub audio_auto_connect: bool,
    /// Container id (`{GUID}`) of the Bluetooth audio device quick connect reconnects.
    pub quick_connect_device: String,
    /// Keep a silent stream open to the bound device, so short sounds start without delay.
    pub low_audio_latency: bool,
    pub taskbar_battery: TaskbarBattery,
    pub ear_detection_mode: EarDetectionMode,
    /// Playback paused by ear detection resumes only within this many minutes; 0 means always.
    pub resume_limit_minutes: u32,
    /// A Windows notification when an AirPod or the case runs low.
    pub low_battery_warning: bool,
    /// AirPods bound before, most recent first, the bound one included.
    pub known_devices: Vec<KnownDevice>,
    /// Global shortcut that opens the battery popup, e.g. `Ctrl+Alt+A`; empty means none.
    pub shortcut_popup: String,
    /// Global shortcut that starts quick connect; empty means none.
    pub shortcut_connect: String,
    /// Make the AirPods the Windows default output when they connect, and switch back afterwards.
    pub auto_switch_output: bool,
    /// Mute the AirPods' microphone while they are taken off.
    pub mute_mic_when_removed: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language_locale: String::new(),
            appearance_mode: AppearanceMode::System,
            auto_run: false,
            automatic_ear_detection: true,
            popup_on_lid_open: true,
            rssi_min: -80,
            device_address: 0,
            tray_icon_battery: TrayIconBattery::Disable,
            skipped_version: String::new(),
            include_prereleases: false,
            quick_connect: false,
            audio_auto_connect: false,
            quick_connect_device: String::new(),
            low_audio_latency: false,
            taskbar_battery: TaskbarBattery::Disable,
            ear_detection_mode: EarDetectionMode::BothPods,
            resume_limit_minutes: 0,
            low_battery_warning: true,
            known_devices: Vec::new(),
            shortcut_popup: String::new(),
            shortcut_connect: String::new(),
            auto_switch_output: false,
            mute_mic_when_removed: false,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("cannot access {path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("{path} is not valid settings JSON: {source}")]
    Parse { path: PathBuf, source: serde_json::Error },
}

impl Settings {
    /// Clamps values that came from an older version or a hand-edited file.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        self.rssi_min = self.rssi_min.clamp(*RSSI_MIN_RANGE.start(), *RSSI_MIN_RANGE.end());
        self.known_devices.retain(|device| device.address != 0);
        let mut seen = std::collections::HashSet::new();
        self.known_devices.retain(|device| seen.insert(device.address));
        self.known_devices.truncate(MAX_KNOWN_DEVICES);
        for shortcut in [&mut self.shortcut_popup, &mut self.shortcut_connect] {
            *shortcut = crate::shortcut::normalize(shortcut).unwrap_or_default();
        }
        if self.shortcut_connect == self.shortcut_popup {
            self.shortcut_connect.clear();
        }
        self
    }

    /// Binds `address` and puts it first among the known AirPods.
    pub fn bind(&mut self, address: u64, name: &str) {
        self.device_address = address;
        let name = if name.is_empty() {
            self.known_devices
                .iter()
                .find(|device| device.address == address)
                .map(|device| device.name.clone())
                .unwrap_or_default()
        } else {
            name.to_owned()
        };
        self.known_devices.retain(|device| device.address != address);
        self.known_devices.insert(0, KnownDevice { address, name });
        self.known_devices.truncate(MAX_KNOWN_DEVICES);
    }

    /// Records the name of known AirPods, e.g. bound by version 0.7 before names were kept.
    /// Returns whether anything changed.
    pub fn remember(&mut self, address: u64, name: &str) -> bool {
        if address == 0 || name.is_empty() {
            return false;
        }
        match self.known_devices.iter_mut().find(|device| device.address == address) {
            Some(device) if device.name.is_empty() => {
                name.clone_into(&mut device.name);
                true
            }
            Some(_) => false,
            None => {
                self.known_devices.insert(0, KnownDevice { address, name: name.to_owned() });
                self.known_devices.truncate(MAX_KNOWN_DEVICES);
                true
            }
        }
    }

    /// Removes AirPods from the known list; the bound AirPods stay bound.
    pub fn forget(&mut self, address: u64) {
        self.known_devices.retain(|device| device.address != address);
    }

    /// The resume limit as a duration, `None` for no limit.
    #[must_use]
    pub fn resume_limit(&self) -> Option<std::time::Duration> {
        (self.resume_limit_minutes > 0)
            .then(|| std::time::Duration::from_secs(u64::from(self.resume_limit_minutes) * 60))
    }

    /// Loads the settings, or returns `Ok(None)` when the file does not exist yet.
    pub fn load(path: &Path) -> Result<Option<Self>, SettingsError> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(source) => return Err(SettingsError::Io { path: path.to_owned(), source }),
        };
        let settings: Self =
            serde_json::from_str(&text).map_err(|source| SettingsError::Parse { path: path.to_owned(), source })?;
        Ok(Some(settings.sanitized()))
    }

    /// Writes the settings to a temporary file first, so a crash never leaves a half file.
    pub fn save(&self, path: &Path) -> Result<(), SettingsError> {
        let io_error = |source| SettingsError::Io { path: path.to_owned(), source };
        if let Some(directory) = path.parent() {
            fs::create_dir_all(directory).map_err(io_error)?;
        }
        let text = serde_json::to_string_pretty(self).expect("settings always serialize");
        let temporary = path.with_extension("json.tmp");
        fs::write(&temporary, text).map_err(io_error)?;
        fs::rename(&temporary, path).map_err(io_error)
    }

    /// Settings of the Qt version (registry values as text), so an update keeps the binding.
    /// Unknown or malformed values keep their defaults.
    #[must_use]
    pub fn from_legacy(value: impl Fn(&str) -> Option<String>) -> Self {
        let mut settings = Self::default();
        let boolean = |key: &str| value(key).and_then(|text| text.parse::<bool>().ok());

        if let Some(locale) = value("language_locale") {
            settings.language_locale = locale;
        }
        if let Some(mode) = value("appearance_mode") {
            settings.appearance_mode = match mode.as_str() {
                "Light" => AppearanceMode::Light,
                "Dark" => AppearanceMode::Dark,
                _ => AppearanceMode::System,
            };
        }
        if let Some(auto_run) = boolean("auto_run") {
            settings.auto_run = auto_run;
        }
        if let Some(enabled) = boolean("automatic_ear_detection") {
            settings.automatic_ear_detection = enabled;
        }
        if let Some(enabled) = boolean("popup_on_lid_open") {
            settings.popup_on_lid_open = enabled;
        }
        if let Some(rssi_min) = value("rssi_min").and_then(|text| text.parse().ok()) {
            settings.rssi_min = rssi_min;
        }
        if let Some(address) = value("device_address").and_then(|text| text.parse().ok()) {
            settings.device_address = address;
        }
        if let Some(behavior) = value("tray_icon_battery") {
            settings.tray_icon_battery = match behavior.as_str() {
                "WhenLowBattery" => TrayIconBattery::WhenLowBattery,
                "Always" => TrayIconBattery::Always,
                _ => TrayIconBattery::Disable,
            };
        }
        if let Some(version) = value("skipped_version") {
            settings.skipped_version = version;
        }
        if let Some(enabled) = boolean("tray_quick_connect_enabled") {
            settings.quick_connect = enabled;
        }
        if let Some(enabled) = boolean("audio_auto_connect_enabled") {
            settings.audio_auto_connect = enabled;
        }
        if let Some(device) = value("tray_quick_connect_device_id") {
            settings.quick_connect_device = device;
        }
        if let Some(enabled) = boolean("low_audio_latency") {
            settings.low_audio_latency = enabled;
        }
        if let Some(behavior) = value("battery_on_taskbar") {
            settings.taskbar_battery = match behavior.as_str() {
                "Text" => TaskbarBattery::Text,
                "Icon" => TaskbarBattery::Icon,
                _ => TaskbarBattery::Disable,
            };
        }
        settings.sanitized()
    }
}
