//! The battery popup: a borderless window in the corner of the screen with the cursor.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow, Window, WindowEvent};

pub const LABEL: &str = "popup";
/// Gap to the taskbar and the screen edge, in logical pixels.
const MARGIN: f64 = 12.0;

#[derive(Clone, Serialize)]
struct PopupShow {
    activate: bool,
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    let window = app.get_webview_window(LABEL);
    if window.is_none() {
        log::error!("The popup window does not exist.");
    }
    window
}

/// Moves the popup into the bottom right corner of the work area of the monitor with the cursor.
fn place(app: &AppHandle, window: &WebviewWindow) -> tauri::Result<()> {
    let monitor = match app.cursor_position() {
        Ok(cursor) => app.monitor_from_point(cursor.x, cursor.y)?,
        Err(error) => {
            log::debug!("Cursor position unknown: {error}");
            None
        }
    };
    let Some(monitor) = monitor.or(app.primary_monitor()?) else {
        return Ok(());
    };
    let area = monitor.work_area();
    let size = window.outer_size()?;
    let margin = (MARGIN * monitor.scale_factor()).round() as i32;
    let width = i32::try_from(size.width).unwrap_or(0);
    let height = i32::try_from(size.height).unwrap_or(0);
    let right = area.position.x + i32::try_from(area.size.width).unwrap_or(0);
    let bottom = area.position.y + i32::try_from(area.size.height).unwrap_or(0);
    window.set_position(PhysicalPosition::new(right - width - margin, bottom - height - margin))
}

/// Shows the popup. `activate` is false when the case was opened: the popup must then not take
/// the focus from the app in use.
pub fn show(app: &AppHandle, activate: bool) {
    let Some(window) = window(app) else { return };
    if let Err(error) = place(app, &window) {
        log::warn!("Placing the popup failed: {error}");
    }
    let shown =
        if activate { window.show().and_then(|()| window.set_focus()) } else { show_without_activation(&window) };
    if let Err(error) = shown {
        log::error!("Showing the popup failed: {error}");
        return;
    }
    if let Err(error) = window.emit_to(LABEL, "popup-show", PopupShow { activate }) {
        log::warn!("Announcing the popup failed: {error}");
    }
}

#[cfg(windows)]
fn show_without_activation(window: &WebviewWindow) -> tauri::Result<()> {
    if window.is_visible()? {
        return Ok(());
    }
    apd_windows::window::show_without_activation(window.hwnd()?.0);
    Ok(())
}

#[cfg(not(windows))]
fn show_without_activation(window: &WebviewWindow) -> tauri::Result<()> {
    window.show()
}

/// Asks the popup to slide out; it hides its window when the animation ends.
pub fn request_hide(app: &AppHandle) {
    if let Err(error) = app.emit_to(LABEL, "popup-hide", ()) {
        log::warn!("Hiding the popup failed: {error}");
    }
}

pub fn hide(app: &AppHandle) -> tauri::Result<()> {
    window(app).map_or(Ok(()), |window| window.hide())
}

/// Tray click: show the popup, or slide it out when it is open.
pub fn toggle(app: &AppHandle) {
    match window(app).map(|window| window.is_visible()) {
        Some(Ok(true)) => request_hide(app),
        Some(Ok(false)) => show(app, true),
        Some(Err(error)) => log::warn!("Reading the popup visibility failed: {error}"),
        None => {}
    }
}

/// An activated popup slides out when the user clicks elsewhere.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if window.label() == LABEL && matches!(event, WindowEvent::Focused(false)) {
        request_hide(window.app_handle());
    }
}
