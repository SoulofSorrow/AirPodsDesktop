//! The battery popup: a borderless window in the corner of the screen with the cursor.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow, Window, WindowEvent};

pub const LABEL: &str = "popup";
/// Gap to the taskbar and the screen edge, in logical pixels.
const MARGIN: f64 = 12.0;
/// The slide-out takes 250 ms; after this long the window is hidden even if the page did not
/// confirm it, so it can never stay open as an invisible area.
const HIDE_FALLBACK: Duration = Duration::from_millis(700);
/// Focus changes right after a tray click belong to the click itself (the taskbar takes the
/// focus back for a moment), not to the user leaving the popup.
const FOCUS_GRACE: Duration = Duration::from_millis(400);

/// Counts shows, so an outside-click watcher of an older show stops.
static GENERATION: AtomicU64 = AtomicU64::new(0);
/// How often the outside-click watcher looks at the mouse.
const WATCH_INTERVAL: Duration = Duration::from_millis(40);

/// When a hide was last requested. A tray click that closes the popup first closes it with the
/// button press (focus loss or outside click); the release that follows must not open it again.
static HIDE_REQUESTED_AT: Mutex<Option<Instant>> = Mutex::new(None);
const REOPEN_GUARD: Duration = Duration::from_millis(600);

/// When the popup was last shown, for [`FOCUS_GRACE`] and the hide fallback.
static SHOWN_AT: Mutex<Option<Instant>> = Mutex::new(None);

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
    *SHOWN_AT.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Instant::now());
    let shown =
        if activate { window.show().and_then(|()| window.set_focus()) } else { show_without_activation(&window) };
    if let Err(error) = shown {
        log::error!("Showing the popup failed: {error}");
        return;
    }
    log::info!("Popup shown (activate: {activate}).");
    let generation = GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
    if activate {
        watch_outside_clicks(app, generation);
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

/// Closes a popup opened from the tray when the user clicks anywhere outside it. Windows does not
/// always give the popup the focus after a tray click, and without the focus there is no focus
/// loss to react to, so the mouse is watched instead.
#[cfg(windows)]
fn watch_outside_clicks(app: &AppHandle, generation: u64) {
    use apd_windows::window::{mouse_button_down, pointer_outside};

    let Some(window) = window(app) else { return };
    let hwnd = match window.hwnd() {
        Ok(hwnd) => hwnd.0 as isize,
        Err(error) => {
            log::warn!("Watching for clicks outside the popup failed: {error}");
            return;
        }
    };
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("popup-outside".into()).spawn(move || {
        // Wait until the tray click that opened the popup is released.
        let mut armed = false;
        while GENERATION.load(Ordering::Acquire) == generation && window.is_visible().unwrap_or(false) {
            let down = mouse_button_down();
            if !down {
                armed = true;
            } else if armed && pointer_outside(hwnd as *mut std::ffi::c_void) {
                log::info!("Click outside the popup; hiding it.");
                request_hide(&app);
                return;
            }
            std::thread::sleep(WATCH_INTERVAL);
        }
    });
    if let Err(error) = spawned {
        log::warn!("Starting the popup click watcher failed: {error}");
    }
}

#[cfg(not(windows))]
fn watch_outside_clicks(_app: &AppHandle, _generation: u64) {}

/// Asks the popup to slide out; it hides its window when the animation ends. Hides the window
/// itself if the page does not, e.g. because it already counted itself as hidden.
pub fn request_hide(app: &AppHandle) {
    *HIDE_REQUESTED_AT.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Instant::now());
    if let Err(error) = app.emit_to(LABEL, "popup-hide", ()) {
        log::warn!("Hiding the popup failed: {error}");
    }
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("popup-hide".into()).spawn(move || {
        std::thread::sleep(HIDE_FALLBACK);
        let Some(window) = app.get_webview_window(LABEL) else { return };
        // Shown again in the meantime: leave it.
        let reshown = SHOWN_AT
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_some_and(|at| at.elapsed() < HIDE_FALLBACK);
        if !reshown && window.is_visible().unwrap_or(false) {
            log::warn!("The popup page did not hide its window; hiding it.");
            if let Err(error) = window.hide() {
                log::error!("Hiding the popup failed: {error}");
            }
        }
    });
    if let Err(error) = spawned {
        log::warn!("Starting the popup hide check failed: {error}");
    }
}

pub fn hide(app: &AppHandle) -> tauri::Result<()> {
    log::info!("Popup hidden.");
    window(app).map_or(Ok(()), |window| window.hide())
}

/// Tray click: show the popup, or slide it out when it is open.
pub fn toggle(app: &AppHandle) {
    let just_hidden = HIDE_REQUESTED_AT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .is_some_and(|at| at.elapsed() < REOPEN_GUARD);
    match window(app).map(|window| window.is_visible()) {
        Some(Ok(true)) => request_hide(app),
        Some(Ok(false)) if just_hidden => log::debug!("Tray click right after hiding the popup; keeping it closed."),
        Some(Ok(false)) => show(app, true),
        Some(Err(error)) => log::warn!("Reading the popup visibility failed: {error}"),
        None => {}
    }
}

/// An activated popup slides out when the user clicks elsewhere.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if window.label() != LABEL || !matches!(event, WindowEvent::Focused(false)) {
        return;
    }
    let just_shown =
        SHOWN_AT.lock().unwrap_or_else(std::sync::PoisonError::into_inner).is_some_and(|at| at.elapsed() < FOCUS_GRACE);
    if just_shown {
        log::debug!("Ignoring a focus loss right after showing the popup.");
        return;
    }
    request_hide(window.app_handle());
}
