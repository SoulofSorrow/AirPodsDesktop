//! Quick Connect in the app: one thread owns the controller from `apd-core`, runs the blocking
//! Windows work on helper threads and shows the outcome in the popup.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use apd_core::quick_connect::{AudioDevice, Outcome, QuickConnect, RequestResult};
use apd_core::settings::Settings;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::i18n::text;
use crate::popup;
use crate::state::AppState;

pub enum Message {
    /// Tray click with quick connect on.
    Click,
    /// The quick connect shortcut; works without the tray option.
    Shortcut,
    Playback(bool),
    Endpoint {
        id: String,
        connected: bool,
    },
    Finished(RequestResult),
    Devices(Vec<AudioDevice>),
    Settings(Settings),
    Quit,
}

#[derive(Clone)]
pub struct Handle(Sender<Message>);

impl Handle {
    pub fn channel() -> (Self, Receiver<Message>) {
        let (sender, receiver) = mpsc::channel();
        (Self(sender), receiver)
    }

    pub fn send(&self, message: Message) {
        if self.0.send(message).is_err() {
            log::error!("Quick connect is not running.");
        }
    }
}

/// What the popup shows above the batteries.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub text: String,
    pub warning: bool,
    /// Work is under way; the popup keeps the notice until the outcome replaces it.
    pub busy: bool,
}

fn show_outcome(app: &AppHandle, outcome: Outcome, device_name: &str) {
    let locale = app.state::<AppState>().locale();
    let message = |key: &str| text(locale, key).replace("{0}", device_name);
    let (key, warning, busy) = match outcome {
        // The battery popup is the answer to a connected device.
        Outcome::AlreadyConnected | Outcome::Connected => {
            popup::show(app, true);
            return;
        }
        Outcome::Disabled => ("quickConnect.disabled", false, false),
        Outcome::NoDevice => ("quickConnect.noDevice", true, false),
        Outcome::DeviceUnavailable => ("quickConnect.unavailable", true, false),
        Outcome::RequestStarted => ("quickConnect.connecting", false, true),
        Outcome::TimedOut => ("quickConnect.timedOut", true, false),
        Outcome::Failed => ("quickConnect.failed", true, false),
    };
    popup::show(app, false);
    let notice = Notice { text: message(key), warning, busy };
    if let Err(error) = app.emit_to(popup::LABEL, "notice", notice) {
        log::warn!("Showing the quick connect notice failed: {error}");
    }
}

pub fn start(app: AppHandle, settings: Settings, handle: Handle, receiver: Receiver<Message>) {
    let spawned = std::thread::Builder::new()
        .name("quick-connect".into())
        .spawn(move || platform::run(&app, &settings, &handle, &receiver));
    if let Err(error) = spawned {
        log::error!("Starting quick connect failed: {error}");
    }
}

/// Applies settings to the controller; true when the playback monitor must run.
fn configure(controller: &mut QuickConnect, settings: &Settings) -> bool {
    controller.set_enabled(settings.quick_connect);
    controller.set_auto_connect(settings.audio_auto_connect);
    controller.set_device_id(&settings.quick_connect_device);
    settings.audio_auto_connect && !settings.quick_connect_device.is_empty()
}

fn wait_for(controller: &QuickConnect, receiver: &Receiver<Message>) -> Result<Message, RecvTimeoutError> {
    match controller.deadline() {
        Some(deadline) => receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())),
        // Nothing to time out: wake up now and then anyway, the cost is nil.
        None => receiver.recv_timeout(Duration::from_secs(60)),
    }
}

#[cfg(windows)]
mod platform {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{Receiver, RecvTimeoutError};
    use std::sync::Arc;
    use std::thread::JoinHandle;
    use std::time::Instant;

    use apd_core::quick_connect::{normalize_id, Action, Outcome, PlaybackDebouncer, QuickConnect, RequestResult};
    use apd_core::settings::Settings;
    use apd_windows::audio::{self, Reconnector};
    use tauri::AppHandle;

    use super::{configure, show_outcome, wait_for, Handle, Message};

    /// Polls the audio sessions while automatic connection is on.
    struct PlaybackMonitor {
        stop: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl PlaybackMonitor {
        fn start(handle: Handle) -> Option<Self> {
            let stop = Arc::new(AtomicBool::new(false));
            let thread = {
                let stop = Arc::clone(&stop);
                std::thread::Builder::new().name("playback".into()).spawn(move || {
                    let mut debouncer = PlaybackDebouncer::default();
                    while !stop.load(Ordering::Relaxed) {
                        if let Some(playing) = debouncer.sample(audio::other_apps_playing(), Instant::now()) {
                            handle.send(Message::Playback(playing));
                        }
                        std::thread::sleep(PlaybackDebouncer::POLL_INTERVAL);
                    }
                })
            };
            match thread {
                Ok(thread) => Some(Self { stop, thread: Some(thread) }),
                Err(error) => {
                    log::error!("Starting the playback monitor failed: {error}");
                    None
                }
            }
        }
    }

    impl Drop for PlaybackMonitor {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(thread) = self.thread.take() {
                if thread.join().is_err() {
                    log::error!("The playback monitor panicked.");
                }
            }
        }
    }

    /// Lists the devices and asks for the reconnect, off the controller's thread: the driver
    /// decides when the request returns.
    fn spawn_request(reconnector: Arc<Reconnector>, handle: Handle, device_id: String) {
        let work = move || {
            let devices = match audio::audio_devices() {
                Ok(devices) => devices,
                Err(error) => {
                    log::warn!("Listing the Bluetooth audio devices failed: {error}");
                    Vec::new()
                }
            };
            let device = devices.iter().find(|device| normalize_id(&device.id) == normalize_id(&device_id)).cloned();
            handle.send(Message::Devices(devices));
            let result = match device {
                None => RequestResult { device_name: String::new(), outcome: Outcome::DeviceUnavailable },
                Some(device) if device.connected => {
                    RequestResult { device_name: device.name, outcome: Outcome::AlreadyConnected }
                }
                Some(device) => {
                    let outcome = match reconnector.request(&device.id) {
                        Ok(true) => Outcome::RequestStarted,
                        Ok(false) => Outcome::Failed,
                        Err(error) => {
                            log::warn!("The reconnect request failed: {error}");
                            Outcome::Failed
                        }
                    };
                    RequestResult { device_name: device.name, outcome }
                }
            };
            handle.send(Message::Finished(result));
        };
        if let Err(error) = std::thread::Builder::new().name("reconnect".into()).spawn(work) {
            log::error!("Starting the reconnect request failed: {error}");
        }
    }

    pub fn run(app: &AppHandle, settings: &Settings, handle: &Handle, receiver: &Receiver<Message>) {
        let reconnector = {
            let handle = handle.clone();
            Reconnector::new(move |id, connected| handle.send(Message::Endpoint { id, connected }))
        };
        let reconnector = match reconnector {
            Ok(reconnector) => Some(Arc::new(reconnector)),
            Err(error) => {
                log::error!("Quick connect is unavailable: {error}");
                None
            }
        };
        let mut controller = QuickConnect::default();
        let mut monitor =
            configure(&mut controller, settings).then(|| PlaybackMonitor::start(handle.clone())).flatten();

        loop {
            let now = Instant::now();
            let actions = match wait_for(&controller, receiver) {
                Ok(Message::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => controller.tick(Instant::now()),
                Ok(Message::Click) => controller.request(now),
                Ok(Message::Shortcut) => controller.request_by_shortcut(now),
                Ok(Message::Playback(playing)) => controller.on_playback(playing, now),
                Ok(Message::Endpoint { id, connected }) => controller.on_endpoint_state(&id, connected, now),
                Ok(Message::Finished(result)) => controller.on_request_finished(result, now),
                Ok(Message::Devices(devices)) => {
                    controller.set_devices(devices);
                    Vec::new()
                }
                Ok(Message::Settings(settings)) => {
                    let wanted = configure(&mut controller, &settings);
                    if wanted && monitor.is_none() {
                        monitor = PlaybackMonitor::start(handle.clone());
                    } else if !wanted {
                        monitor = None;
                    }
                    Vec::new()
                }
            };
            for action in actions {
                match action {
                    Action::Start { device_id } => match &reconnector {
                        Some(reconnector) => spawn_request(Arc::clone(reconnector), handle.clone(), device_id),
                        None => {
                            let result = RequestResult { device_name: String::new(), outcome: Outcome::Failed };
                            for action in controller.on_request_finished(result, Instant::now()) {
                                if let Action::Notify { outcome, device_name } = action {
                                    show_outcome(app, outcome, &device_name);
                                }
                            }
                        }
                    },
                    Action::Notify { outcome, device_name } => show_outcome(app, outcome, &device_name),
                    Action::StopObserving => {
                        if let Some(reconnector) = &reconnector {
                            reconnector.stop_observing();
                        }
                    }
                }
            }
        }
        drop(monitor);
        log::info!("Quick connect stopped.");
    }
}

#[cfg(not(windows))]
mod platform {
    use std::sync::mpsc::{Receiver, RecvTimeoutError};
    use std::time::Instant;

    use apd_core::quick_connect::{Action, QuickConnect};
    use apd_core::settings::Settings;
    use tauri::AppHandle;

    use super::{configure, show_outcome, wait_for, Handle, Message};

    /// Without Windows there is nothing to reconnect; clicks still get an answer.
    pub fn run(app: &AppHandle, settings: &Settings, _handle: &Handle, receiver: &Receiver<Message>) {
        let mut controller = QuickConnect::default();
        configure(&mut controller, settings);
        loop {
            let actions = match wait_for(&controller, receiver) {
                Ok(Message::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(Message::Click) => controller.request(Instant::now()),
                Ok(Message::Shortcut) => controller.request_by_shortcut(Instant::now()),
                Ok(Message::Settings(settings)) => {
                    configure(&mut controller, &settings);
                    Vec::new()
                }
                Ok(_) | Err(RecvTimeoutError::Timeout) => Vec::new(),
            };
            for action in actions {
                if let Action::Notify { outcome, device_name } = action {
                    show_outcome(app, outcome, &device_name);
                }
            }
        }
    }
}

/// Paired Bluetooth audio devices, for the device choice in the settings.
#[cfg(windows)]
pub fn audio_devices() -> Result<Vec<AudioDevice>, String> {
    apd_windows::audio::audio_devices().map_err(|error| error.to_string())
}

#[cfg(not(windows))]
pub fn audio_devices() -> Result<Vec<AudioDevice>, String> {
    Ok(Vec::new())
}
