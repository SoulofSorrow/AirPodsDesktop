//! Window helpers that Tauri does not offer.

use std::ffi::c_void;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNOACTIVATE};

/// Shows a window without taking the focus from the app in use, e.g. when the case is opened
/// while the user is typing.
pub fn show_without_activation(hwnd: *mut c_void) {
    // SAFETY: `ShowWindow` validates the handle and only fails for invalid ones; the return value
    // is the previous visibility, not an error.
    let _ = unsafe { ShowWindow(HWND(hwnd), SW_SHOWNOACTIVATE) };
}
