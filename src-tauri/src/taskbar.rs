//! The battery display in the taskbar, following the settings and the presentation.

use apd_core::presentation::Presentation;
use apd_core::settings::TaskbarBattery;
use tauri::AppHandle;

#[derive(Default)]
pub struct Taskbar {
    #[cfg(windows)]
    inner: platform::Inner,
}

#[cfg(windows)]
mod platform {
    use std::sync::{Mutex, PoisonError};

    use apd_core::presentation::{BatteryPresentation, Presentation, Status};
    use apd_core::settings::TaskbarBattery;
    use apd_windows::taskbar::{Click, Content, PodLevel, Style, TaskbarDisplay};
    use tauri::AppHandle;

    #[derive(Default)]
    pub struct Inner {
        display: Mutex<Option<TaskbarDisplay>>,
        mode: Mutex<TaskbarBattery>,
    }

    fn content(mode: TaskbarBattery, presentation: &Presentation) -> Option<Content> {
        let style = match mode {
            TaskbarBattery::Disable => return None,
            TaskbarBattery::Text => Style::Text,
            TaskbarBattery::Icon => Style::Icon,
        };
        if presentation.status != Status::Connected {
            return None;
        }
        let level = |battery: &BatteryPresentation| {
            battery.visible.then_some(PodLevel { level: battery.value, charging: battery.charging })
        };
        Some(Content { style, left: level(&presentation.left_battery), right: level(&presentation.right_battery) })
    }

    impl Inner {
        pub fn configure(&self, app: &AppHandle, mode: TaskbarBattery) {
            *self.mode.lock().unwrap_or_else(PoisonError::into_inner) = mode;
            let mut display = self.display.lock().unwrap_or_else(PoisonError::into_inner);
            if mode == TaskbarBattery::Disable {
                // Dropping it restores the task buttons.
                *display = None;
                return;
            }
            if display.is_none() {
                let app = app.clone();
                match TaskbarDisplay::start(move |click| match click {
                    Click::Left => crate::popup::toggle(&app),
                    Click::Right => crate::settings_window::open(&app, None),
                }) {
                    Ok(started) => *display = Some(started),
                    Err(error) => log::error!("Starting the taskbar display failed: {error}"),
                }
            }
        }

        pub fn show(&self, presentation: &Presentation) {
            let mode = *self.mode.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(display) = self.display.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
                display.set(content(mode, presentation));
            }
        }

        pub fn stop(&self) {
            *self.display.lock().unwrap_or_else(PoisonError::into_inner) = None;
        }
    }
}

impl Taskbar {
    /// Starts or stops the display for `mode`.
    pub fn configure(&self, app: &AppHandle, mode: TaskbarBattery) {
        #[cfg(windows)]
        self.inner.configure(app, mode);
        #[cfg(not(windows))]
        let _ = (app, mode);
    }

    pub fn show(&self, presentation: &Presentation) {
        #[cfg(windows)]
        self.inner.show(presentation);
        #[cfg(not(windows))]
        let _ = presentation;
    }

    /// Removes the display before the app quits, so the task buttons get their room back.
    pub fn stop(&self) {
        #[cfg(windows)]
        self.inner.stop();
    }
}
