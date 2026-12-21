//! The tray icon: click for the popup, right-click for the menu, battery in the tooltip.

use apd_core::presentation::{BatteryPresentation, Presentation, Status};
use apd_core::settings::TrayIconBattery;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_opener::OpenerExt;

use crate::i18n::text;
use crate::state::AppState;
use crate::{battery_icon, popup, settings_window};

const ID: &str = "main";
/// Menu ids of the device switch entries, followed by the Bluetooth address.
const SWITCH_PREFIX: &str = "switch:";
const ICON: &[u8] = include_bytes!("../icons/32x32.png");

fn base_icon() -> tauri::Result<Image<'static>> {
    Image::from_bytes(ICON)
}

fn build_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let state = app.state::<AppState>();
    let locale = state.locale();
    let menu = Menu::new(app)?;
    if state.update().is_some() {
        menu.append(&MenuItem::with_id(app, "update", text(locale, "tray.newVersion"), true, None::<&str>)?)?;
        menu.append(&PredefinedMenuItem::separator(app)?)?;
    }
    let settings = state.settings();
    if settings.known_devices.len() > 1 {
        let switch = Submenu::new(app, text(locale, "tray.switchDevice"), true)?;
        for device in &settings.known_devices {
            let name = if device.name.is_empty() { format!("{:012X}", device.address) } else { device.name.clone() };
            let current = device.address == settings.device_address;
            let item = CheckMenuItem::with_id(
                app,
                format!("{SWITCH_PREFIX}{}", device.address),
                name,
                !current,
                current,
                None::<&str>,
            )?;
            switch.append(&item)?;
        }
        menu.append(&switch)?;
    }
    menu.append(&MenuItem::with_id(app, "settings", text(locale, "tray.settings"), true, None::<&str>)?)?;
    menu.append(&MenuItem::with_id(app, "about", text(locale, "tray.about"), true, None::<&str>)?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(app, "quit", text(locale, "tray.quit"), true, None::<&str>)?)?;
    Ok(menu)
}

fn on_menu(app: &AppHandle, id: &str) {
    match id {
        "settings" => settings_window::open(app, None),
        "about" => settings_window::open(app, Some("about")),
        "update" => {
            if let Some(update) = app.state::<AppState>().update() {
                if let Err(error) = app.opener().open_url(&update.url, None::<&str>) {
                    log::error!("Opening the release page failed: {error}");
                }
            }
        }
        "quit" => crate::quit(app),
        _ => {
            let Some(address) = id.strip_prefix(SWITCH_PREFIX).and_then(|address| address.parse::<u64>().ok()) else {
                return;
            };
            if let Err(error) = crate::commands::bind(app, &app.state::<AppState>(), address, "") {
                log::error!("Switching the AirPods failed: {error}");
            }
        }
    }
}

/// With quick connect on, a click connects the device; its outcome opens the popup.
fn on_click(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.settings().quick_connect {
        state.quick_connect.send(crate::quick_connect::Message::Click);
    } else {
        popup::toggle(app);
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    TrayIconBuilder::with_id(ID)
        .icon(base_icon()?)
        .tooltip("AirPodsDesktop")
        .menu(&build_menu(app)?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| on_menu(app, event.id().as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                on_click(tray.app_handle());
            }
        })
        .build(app)?;
    refresh(app);
    Ok(())
}

/// Rebuilds the menu after the language or the update state changed.
pub fn rebuild_menu(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(ID) else { return };
    if let Err(error) = build_menu(app).and_then(|menu| tray.set_menu(Some(menu))) {
        log::warn!("Rebuilding the tray menu failed: {error}");
    }
}

fn battery_line(locale: &str, key: &str, battery: &BatteryPresentation) -> Option<String> {
    battery.visible.then(|| {
        let charging = if battery.charging { format!(" ({})", text(locale, "tray.charging")) } else { String::new() };
        format!("{}: {}%{charging}", text(locale, key), battery.value)
    })
}

/// Tooltip text: the device and its batteries, or the status.
#[must_use]
pub fn tooltip(locale: &str, presentation: &Presentation) -> String {
    if presentation.status != Status::Connected {
        let key = match presentation.status {
            Status::Unavailable => "status.unavailable",
            Status::Unbound => "status.unbound",
            _ => "status.disconnected",
        };
        return format!("AirPodsDesktop\n{}", text(locale, key));
    }
    let mut lines = vec![presentation.title.clone().unwrap_or_else(|| "AirPodsDesktop".into())];
    let pods = [
        ("tray.left", &presentation.left_battery),
        ("tray.right", &presentation.right_battery),
        ("tray.case", &presentation.case_battery),
    ];
    lines.extend(pods.iter().filter_map(|(key, battery)| battery_line(locale, key, battery)));
    lines.join("\n")
}

/// The level to draw on the icon, if any: the emptier pod, and whether it is low.
#[must_use]
pub fn icon_level(mode: TrayIconBattery, presentation: &Presentation) -> Option<(u8, bool)> {
    if presentation.status != Status::Connected {
        return None;
    }
    let level = [presentation.left_battery, presentation.right_battery]
        .iter()
        .filter(|battery| battery.visible)
        .map(|battery| battery.value)
        .min()?;
    let low = level <= apd_core::advertisement::Battery::LOW_THRESHOLD;
    match mode {
        TrayIconBattery::Disable => None,
        TrayIconBattery::WhenLowBattery => low.then_some((level, low)),
        TrayIconBattery::Always => Some((level, low)),
    }
}

/// Updates the tooltip and the icon from the current presentation.
pub fn refresh(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(ID) else { return };
    let state = app.state::<AppState>();
    let presentation = state.presentation();
    let mode = state.settings().tray_icon_battery;

    if let Err(error) = tray.set_tooltip(Some(tooltip(state.locale(), &presentation))) {
        log::warn!("Updating the tray tooltip failed: {error}");
    }
    let icon = base_icon().map(|base| match icon_level(mode, &presentation) {
        Some((level, low)) => {
            let rgba = battery_icon::render(base.rgba(), base.width(), base.height(), level, low);
            Image::new_owned(rgba, base.width(), base.height())
        }
        None => base,
    });
    if let Err(error) = icon.and_then(|icon| tray.set_icon(Some(icon))) {
        log::warn!("Updating the tray icon failed: {error}");
    }
}

#[cfg(test)]
mod tests {
    use apd_core::presentation::BatteryBadge;

    use super::*;

    fn battery(value: u8, charging: bool) -> BatteryPresentation {
        BatteryPresentation { visible: true, charging, value, badge: BatteryBadge::None }
    }

    fn connected() -> Presentation {
        Presentation {
            status: Status::Connected,
            title: Some("AirPods Pro".into()),
            left_battery: battery(80, false),
            right_battery: battery(15, false),
            case_battery: battery(50, true),
            ..Presentation::default()
        }
    }

    #[test]
    fn lists_batteries() {
        assert_eq!(tooltip("en", &connected()), "AirPods Pro\nLeft: 80%\nRight: 15%\nCase: 50% (charging)");
        let unbound = Presentation { status: Status::Unbound, ..Presentation::default() };
        assert_eq!(tooltip("en", &unbound), "AirPodsDesktop\nWaiting for Binding");
    }

    #[test]
    fn draws_the_emptier_pod() {
        assert_eq!(icon_level(TrayIconBattery::Always, &connected()), Some((15, true)));
        assert_eq!(icon_level(TrayIconBattery::WhenLowBattery, &connected()), Some((15, true)));
        assert_eq!(icon_level(TrayIconBattery::Disable, &connected()), None);
        let mut full = connected();
        full.right_battery = battery(90, false);
        assert_eq!(icon_level(TrayIconBattery::WhenLowBattery, &full), None);
        assert_eq!(icon_level(TrayIconBattery::Always, &full), Some((80, false)));
        assert_eq!(icon_level(TrayIconBattery::Always, &Presentation::default()), None);
    }
}
