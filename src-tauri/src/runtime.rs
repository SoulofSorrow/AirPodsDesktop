//! The device runtime: one thread that owns the Bluetooth watcher, the bound device and the
//! tracker, fed by a channel. Windows callbacks only post messages to it.

use std::sync::mpsc::{self, Receiver, Sender};

use apd_core::advertisement::RawAdvertisement;
use apd_core::settings::Settings;
use tauri::AppHandle;

pub enum Message {
    Advertisement(RawAdvertisement),
    /// The watcher stopped, with an error description unless stopped on purpose.
    ScannerStopped(Option<String>),
    Connection(bool),
    /// Bind the device with this address, which is already saved in the settings.
    Bind(u64),
    Unbind,
    Settings(Settings),
    Quit,
}

/// Sends messages to the runtime thread.
#[derive(Clone)]
pub struct Runtime(Sender<Message>);

impl Runtime {
    pub fn channel() -> (Self, Receiver<Message>) {
        let (sender, receiver) = mpsc::channel();
        (Self(sender), receiver)
    }

    pub fn send(&self, message: Message) {
        if self.0.send(message).is_err() {
            log::error!("The device runtime is not running.");
        }
    }
}

/// Starts the runtime thread. `AppState` must be managed already.
pub fn start(app: AppHandle, settings: Settings, runtime: Runtime, receiver: Receiver<Message>) {
    let spawned = std::thread::Builder::new()
        .name("device".into())
        .spawn(move || platform::run(app, settings, runtime, receiver));
    if let Err(error) = spawned {
        log::error!("Starting the device runtime failed: {error}");
    }
}

#[cfg(windows)]
mod platform {
    use std::sync::mpsc::{Receiver, RecvTimeoutError};
    use std::time::{Duration, Instant};

    use apd_core::presentation::{Status, ViewModel};
    use apd_core::settings::Settings;
    use apd_core::tracker::{DeviceTracker, TrackerEvent};
    use apd_windows::advertisement::AdvertisementWatcher;
    use apd_windows::devices::{BoundDevice, Lookup};
    use apd_windows::media::MediaController;
    use tauri::{AppHandle, Manager};

    use super::{Message, Runtime};
    use crate::{popup, publish, state::AppState};

    const TICK: Duration = Duration::from_secs(1);
    /// Wait before starting a stopped watcher again, e.g. after the radio was switched off.
    const RESTART_DELAY: Duration = Duration::from_secs(3);
    /// Wait before looking for the bound device again while Bluetooth is unavailable.
    const LOOKUP_RETRY: Duration = Duration::from_secs(30);

    struct Device {
        app: AppHandle,
        runtime: Runtime,
        settings: Settings,
        tracker: DeviceTracker,
        view: ViewModel,
        media: MediaController,
        watcher: Option<AdvertisementWatcher>,
        restart_at: Option<Instant>,
        bound: Option<BoundDevice>,
        lookup_at: Option<Instant>,
        /// The popup is shown because the case was opened, so closing it hides the popup again.
        popup_for_lid: bool,
    }

    pub fn run(app: AppHandle, settings: Settings, runtime: Runtime, receiver: Receiver<Message>) {
        if let Err(error) = apd_windows::init() {
            log::error!("COM initialization failed: {error}");
        }
        let mut tracker = DeviceTracker::default();
        tracker.set_rssi_min(settings.rssi_min);
        let mut device = Device {
            app,
            runtime,
            settings,
            tracker,
            view: ViewModel::default(),
            media: MediaController::default(),
            watcher: None,
            restart_at: None,
            bound: None,
            lookup_at: None,
            popup_for_lid: false,
        };
        device.start();

        let mut next_tick = Instant::now() + TICK;
        loop {
            match receiver.recv_timeout(next_tick.saturating_duration_since(Instant::now())) {
                Ok(Message::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(message) => device.handle(message),
                Err(RecvTimeoutError::Timeout) => {}
            }
            let now = Instant::now();
            if now >= next_tick {
                next_tick = now + TICK;
                device.tick(now);
            }
        }
        device.stop();
        log::info!("Device runtime stopped.");
    }

    impl Device {
        fn start(&mut self) {
            self.view.unavailable();
            self.start_watcher();
            if self.settings.device_address == 0 {
                self.view.unbind();
            } else {
                self.look_up();
            }
            self.publish();
        }

        fn stop(&mut self) {
            if let Some(watcher) = self.watcher.take() {
                if let Err(error) = watcher.stop() {
                    log::warn!("Stopping the Bluetooth watcher failed: {error}");
                }
            }
            self.bound = None;
        }

        fn handle(&mut self, message: Message) {
            match message {
                Message::Advertisement(raw) => {
                    if self.settings.device_address != 0 && self.view.status() != Status::Unavailable {
                        let events = self.tracker.on_advertisement(&raw, Instant::now());
                        self.apply(events);
                    }
                }
                Message::ScannerStopped(None) => {}
                Message::ScannerStopped(Some(reason)) => {
                    log::warn!("The Bluetooth watcher stopped: {reason}");
                    self.watcher = None;
                    self.view.unavailable();
                    self.restart_at = Some(Instant::now() + RESTART_DELAY);
                    self.publish();
                }
                Message::Connection(connected) => {
                    log::info!("Bound device connected: {connected}");
                    let events = self.tracker.set_connected(connected);
                    self.apply(events);
                }
                Message::Bind(address) => {
                    self.unbind();
                    self.settings.device_address = address;
                    if self.watcher.is_some() {
                        self.view.bind();
                    }
                    self.look_up();
                    self.publish();
                }
                Message::Unbind => {
                    self.settings.device_address = 0;
                    self.unbind();
                }
                Message::Settings(settings) => {
                    self.tracker.set_rssi_min(settings.rssi_min);
                    let address = self.settings.device_address;
                    self.settings = settings;
                    self.settings.device_address = address;
                }
                Message::Quit => {}
            }
        }

        fn tick(&mut self, now: Instant) {
            if self.restart_at.is_some_and(|at| now >= at) {
                self.start_watcher();
                self.publish();
            }
            if self.lookup_at.is_some_and(|at| now >= at) {
                self.look_up();
            }
            let events = self.tracker.tick(now);
            self.apply(events);
        }

        fn start_watcher(&mut self) {
            self.restart_at = None;
            let received = self.runtime.clone();
            let stopped = self.runtime.clone();
            let watcher = AdvertisementWatcher::new(
                move |raw| received.send(Message::Advertisement(raw)),
                move |reason| stopped.send(Message::ScannerStopped(reason)),
            )
            .and_then(|watcher| watcher.start().map(|()| watcher));
            match watcher {
                Ok(watcher) => {
                    log::info!("Bluetooth watcher started.");
                    self.watcher = Some(watcher);
                    self.view.available();
                    if self.settings.device_address == 0 {
                        self.view.unbind();
                    }
                }
                Err(error) => {
                    log::warn!("Starting the Bluetooth watcher failed: {error}");
                    self.watcher = None;
                    self.view.unavailable();
                    self.restart_at = Some(Instant::now() + RESTART_DELAY);
                }
            }
        }

        fn look_up(&mut self) {
            self.lookup_at = None;
            let address = self.settings.device_address;
            if address == 0 {
                return;
            }
            match BoundDevice::look_up(address) {
                Lookup::Found(mut device) => {
                    let runtime = self.runtime.clone();
                    if let Err(error) = device.on_connection_changed(move |connected| {
                        runtime.send(Message::Connection(connected));
                    }) {
                        log::warn!("Watching the connection of the bound device failed: {error}");
                    }
                    let description = device.description().clone();
                    log::info!("Bound device found: {} ({:#06x})", description.name, description.product_id);
                    let mut events = self.tracker.bind(description.product_id, &description.name);
                    events.extend(self.tracker.set_connected(device.is_connected()));
                    self.bound = Some(device);
                    self.apply(events);
                }
                Lookup::Unpaired => {
                    log::warn!("The bound device is no longer paired; unbinding.");
                    let app = self.app.clone();
                    if let Err(error) =
                        app.state::<AppState>().update_settings(&app, |settings| settings.device_address = 0)
                    {
                        log::error!("Saving the unbinding failed: {error}");
                    }
                    self.settings.device_address = 0;
                    self.unbind();
                }
                Lookup::Unavailable => self.lookup_at = Some(Instant::now() + LOOKUP_RETRY),
            }
        }

        fn unbind(&mut self) {
            self.bound = None;
            self.lookup_at = None;
            let events = self.tracker.unbind();
            self.apply(events);
            self.view.unbind();
            self.publish();
        }

        fn apply(&mut self, events: Vec<TrackerEvent>) {
            if events.is_empty() {
                return;
            }
            for event in events {
                match event {
                    TrackerEvent::StateUpdated(state) => {
                        if self.view.status() != Status::Unavailable {
                            self.view.update_state(state);
                        }
                    }
                    TrackerEvent::Disconnected => self.view.disconnect(),
                    TrackerEvent::LidToggled(true) => {
                        if self.settings.popup_on_lid_open {
                            self.popup_for_lid = true;
                            popup::show(&self.app, false);
                        }
                    }
                    TrackerEvent::LidToggled(false) => {
                        if std::mem::take(&mut self.popup_for_lid) {
                            popup::request_hide(&self.app);
                        }
                    }
                    TrackerEvent::BothInEar(in_ear) => {
                        if self.settings.automatic_ear_detection {
                            let result = if in_ear { self.media.resume() } else { self.media.pause() };
                            if let Err(error) = result {
                                log::warn!("Controlling media failed: {error}");
                            }
                        }
                    }
                }
            }
            self.publish();
        }

        fn publish(&self) {
            publish(&self.app, self.view.present());
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use std::sync::mpsc::Receiver;

    use apd_core::presentation::ViewModel;
    use apd_core::settings::Settings;
    use tauri::AppHandle;

    use super::{Message, Runtime};

    /// Bluetooth access exists for Windows only; elsewhere the app shows "unavailable".
    pub fn run(app: AppHandle, _settings: Settings, _runtime: Runtime, receiver: Receiver<Message>) {
        let mut view = ViewModel::default();
        view.unavailable();
        crate::publish(&app, view.present());
        while !matches!(receiver.recv(), Ok(Message::Quit) | Err(_)) {}
    }
}
