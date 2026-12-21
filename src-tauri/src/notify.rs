//! Windows notifications.

use apd_core::battery_alert::{Part, Warning};
use apd_core::presentation::Presentation;
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::i18n::text;
use crate::state::AppState;

/// One notification for every battery that just ran low, e.g. "Left: 15%, Case: 10%".
pub fn low_battery(app: &AppHandle, presentation: &Presentation, warnings: &[Warning]) {
    let locale = app.state::<AppState>().locale();
    let parts: Vec<String> = warnings
        .iter()
        .map(|warning| {
            let key = match warning.part {
                Part::Left => "tray.left",
                Part::Right => "tray.right",
                Part::Case => "tray.case",
            };
            format!("{}: {}%", text(locale, key), warning.level)
        })
        .collect();
    let device = presentation.title.clone().unwrap_or_else(|| "AirPods".into());
    let shown = app
        .notification()
        .builder()
        .title(text(locale, "notify.lowBatteryTitle"))
        .body(format!("{device}\n{}", parts.join(", ")))
        .show();
    if let Err(error) = shown {
        log::warn!("Showing the low battery notification failed: {error}");
    }
}
