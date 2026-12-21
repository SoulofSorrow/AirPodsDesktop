//! Window helpers that Tauri does not offer.

use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect, ShowWindow, SW_SHOWNOACTIVATE};

/// Shows a window without taking the focus from the app in use, e.g. when the case is opened
/// while the user is typing.
pub fn show_without_activation(hwnd: *mut c_void) {
    // SAFETY: `ShowWindow` validates the handle and only fails for invalid ones; the return value
    // is the previous visibility, not an error.
    let _ = unsafe { ShowWindow(HWND(hwnd), SW_SHOWNOACTIVATE) };
}

/// Whether a mouse button is down right now, anywhere on the screen.
#[must_use]
pub fn mouse_button_down() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|key| {
        // SAFETY: reads the global key state; no pointers involved. The high bit means "down".
        let state = unsafe { GetAsyncKeyState(i32::from(key.0)) };
        state < 0
    })
}

/// Whether the mouse pointer is outside the window. False when either cannot be read.
#[must_use]
pub fn pointer_outside(hwnd: *mut c_void) -> bool {
    let mut point = POINT::default();
    let mut rect = RECT::default();
    // SAFETY: valid out pointers; a stale handle only makes the call fail.
    let read = unsafe { GetCursorPos(&mut point).is_ok() && GetWindowRect(HWND(hwnd), &mut rect).is_ok() };
    read && (point.x < rect.left || point.x >= rect.right || point.y < rect.top || point.y >= rect.bottom)
}
