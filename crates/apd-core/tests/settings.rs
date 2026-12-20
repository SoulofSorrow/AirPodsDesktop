use std::collections::HashMap;

use apd_core::settings::{AppearanceMode, Settings, TrayIconBattery};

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
    ]);
    let settings = Settings::from_legacy(|key| legacy.get(key).map(|value| (*value).to_owned()));
    assert!(settings.auto_run);
    assert_eq!(settings.appearance_mode, AppearanceMode::Dark);
    assert_eq!(settings.device_address, 202_481_601_371_222);
    assert_eq!(settings.rssi_min, -70);
    assert_eq!(settings.tray_icon_battery, TrayIconBattery::WhenLowBattery);
    assert!(settings.automatic_ear_detection, "malformed values keep their defaults");
}
