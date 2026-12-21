//! The settings window, created when needed and closed for real when the user closes it.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::state::AppState;

pub const LABEL: &str = "settings";

/// Set while a thread builds the window, so a second click does not build another one.
static OPENING: AtomicBool = AtomicBool::new(false);

/// Opens the settings, on `section` when given.
pub fn open(app: &AppHandle, section: Option<&str>) {
    let section = section.unwrap_or("general");
    if let Some(window) = app.get_webview_window(LABEL) {
        if let Err(error) = window.emit_to(LABEL, "settings-section", section) {
            log::warn!("Switching the settings section failed: {error}");
        }
        let shown = window.unminimize().and_then(|()| window.show()).and_then(|()| window.set_focus());
        if let Err(error) = shown {
            log::warn!("Showing the settings failed: {error}");
        }
        return;
    }

    if OPENING.swap(true, Ordering::AcqRel) {
        return;
    }
    let title = crate::i18n::text(app.state::<AppState>().locale(), "settings.title");
    // The section is passed as a JSON string, so no text can break out of the script.
    let section = serde_json::to_string(section).unwrap_or_else(|_| "\"general\"".into());
    let app = app.clone();
    // Building a webview window from a synchronous command or an event handler deadlocks on
    // Windows (WebView2 waits for the event loop that the caller blocks), which left a white
    // window behind. A thread of its own lets the event loop run while the window is built.
    let spawned = std::thread::Builder::new().name("settings-window".into()).spawn(move || {
        let built = WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App("settings.html".into()))
            .title(title)
            .inner_size(760.0, 560.0)
            .min_inner_size(600.0, 420.0)
            .center()
            .initialization_script(format!("window.__APD_SECTION__ = {section};"))
            .build();
        if let Err(error) = built {
            log::error!("Opening the settings failed: {error}");
        }
        OPENING.store(false, Ordering::Release);
    });
    if let Err(error) = spawned {
        OPENING.store(false, Ordering::Release);
        log::error!("Starting the settings window failed: {error}");
    }
}
