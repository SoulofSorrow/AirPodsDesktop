use std::collections::HashMap;

use apd_core::settings::{AppearanceMode, Settings, TaskbarBattery, TrayIconBattery};

#[test]
fn round_trips_through_a_file() {
    let directory = std::env::temp_dir().join(format!("apd-settings-{}", std::process::id()));
    let path = directory.join("nested").join("settings.json");
    assert_eq!(Settings::load(&path).expect("missing file is fine"), None);

    let settings =
        Settings { device_address: 0x1234_5678, appearance_mode: AppearanceMode::Dark, ..Settings::default() };
    settings.save(&path).expect("save");
    assert_eq!(Settings::load(&path).expect("load"), Some(settings));
    std::fs::remove_dir_all(directory).ok();
}

#[test]
fn fills_missing_fields_and_clamps_values() {
    let directory = std::env::temp_dir().join(format!("apd-settings-partial-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("settings.json");
    std::fs::write(&path, r#"{"rssiMin": -20, "unknownKey": true}"#).unwrap();
    let settings = Settings::load(&path).unwrap().unwrap();
    assert_eq!(settings.rssi_min, -50);
    assert!(settings.automatic_ear_detection);

    std::fs::write(&path, "not json").unwrap();
    assert!(Settings::load(&path).is_err());
    std::fs::remove_dir_all(directory).ok();
}

#[test]
fn migrates_settings_of_the_qt_version() {
    let legacy: HashMap<&str, &str> = HashMap::from([
        ("abi_version", "1"),
        ("auto_run", "true"),
        ("appearance_mode", "Dark"),
        ("device_address", "202481601371222"),
        ("rssi_min", "-70"),
        ("tray_icon_battery", "WhenLowBattery"),
        ("automatic_ear_detection", "not a bool"),
        ("tray_quick_connect_enabled", "true"),
        ("audio_auto_connect_enabled", "true"),
        ("tray_quick_connect_device_id", "{0D2E4A8C-1111-2222-3333-444455556666}"),
        ("low_audio_latency", "true"),
        ("battery_on_taskbar", "Icon"),
    ]);
    let settings = Settings::from_legacy(|key| legacy.get(key).map(|value| (*value).to_owned()));
    assert!(settings.auto_run);
    assert_eq!(settings.appearance_mode, AppearanceMode::Dark);
    assert_eq!(settings.device_address, 202_481_601_371_222);
    assert_eq!(settings.rssi_min, -70);
    assert_eq!(settings.tray_icon_battery, TrayIconBattery::WhenLowBattery);
    assert!(settings.automatic_ear_detection, "malformed values keep their defaults");
    assert!(settings.quick_connect);
    assert!(settings.audio_auto_connect);
    assert_eq!(settings.quick_connect_device, "{0D2E4A8C-1111-2222-3333-444455556666}");
    assert!(settings.low_audio_latency);
    assert_eq!(settings.taskbar_battery, TaskbarBattery::Icon);
}

#[test]
fn reads_files_without_the_newer_fields() {
    let settings: Settings = serde_json::from_str(r#"{"autoRun": true}"#).unwrap();
    assert!(settings.auto_run);
    assert!(!settings.quick_connect);
    assert_eq!(settings.taskbar_battery, TaskbarBattery::Disable);
}

#[test]
fn binding_keeps_a_short_list_of_known_airpods() {
    let mut settings = Settings::default();
    settings.bind(1, "Office");
    settings.bind(2, "Sport");
    settings.bind(1, "");
    assert_eq!(settings.device_address, 1);
    let names: Vec<&str> = settings.known_devices.iter().map(|device| device.name.as_str()).collect();
    assert_eq!(names, ["Office", "Sport"], "rebinding keeps the name and moves it first");
    for address in 10..30 {
        settings.bind(address, "x");
    }
    assert_eq!(settings.known_devices.len(), apd_core::settings::MAX_KNOWN_DEVICES);
    settings.forget(29);
    assert_eq!(settings.device_address, 29, "forgetting does not unbind");
    assert!(settings.known_devices.iter().all(|device| device.address != 29));
}

#[test]
fn sanitizing_drops_broken_known_devices_and_limits_resume() {
    let settings: Settings = serde_json::from_str(
        r#"{"knownDevices":[{"address":0,"name":"a"},{"address":5,"name":"b"},{"address":5,"name":"c"}],
            "resumeLimitMinutes": 15, "earDetectionMode": "anyPod"}"#,
    )
    .unwrap();
    let settings = settings.sanitized();
    assert_eq!(settings.known_devices.len(), 1);
    assert_eq!(settings.resume_limit(), Some(std::time::Duration::from_secs(900)));
    assert_eq!(settings.ear_detection_mode, apd_core::settings::EarDetectionMode::AnyPod);
    assert!(settings.low_battery_warning);
    assert_eq!(Settings::default().resume_limit(), None);
}

#[test]
fn remembers_names_without_reordering() {
    let mut settings = Settings::default();
    settings.bind(1, "");
    settings.bind(2, "Sport");
    assert!(settings.remember(1, "Office"));
    assert!(!settings.remember(1, "Renamed"), "known names stay");
    assert!(!settings.remember(0, "x"));
    assert!(settings.remember(3, "New"));
    let names: Vec<&str> = settings.known_devices.iter().map(|device| device.name.as_str()).collect();
    assert_eq!(names, ["New", "Sport", "Office"]);
}

#[test]
fn sanitizing_normalizes_shortcuts() {
    let settings: Settings =
        serde_json::from_str(r#"{"shortcutPopup":"alt+ctrl+a","shortcutConnect":"Ctrl+Alt+A"}"#).unwrap();
    let settings = settings.sanitized();
    assert_eq!(settings.shortcut_popup, "Ctrl+Alt+A");
    assert_eq!(settings.shortcut_connect, "", "a duplicate is dropped");
    let broken: Settings = serde_json::from_str(r#"{"shortcutPopup":"A"}"#).unwrap();
    assert_eq!(broken.sanitized().shortcut_popup, "");
}
