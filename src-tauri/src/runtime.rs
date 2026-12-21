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

    use apd_core::battery_alert::LowBatteryAlert;
    use apd_core::presentation::{Status, ViewModel};
    use apd_core::settings::Settings;
    use apd_core::tracker::{DeviceTracker, TrackerEvent};
    use apd_core::trackers::ResumeWindow;
    use apd_windows::advertisement::AdvertisementWatcher;
    use apd_windows::audio::{self, SilentStream};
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
    /// Wait before opening the silent stream again; the AirPods' output appears a moment after
    /// they connect.
    const STREAM_RETRY: Duration = Duration::from_secs(10);

    /// Wait before looking for the AirPods' output again after they connected.
    const OUTPUT_RETRY: Duration = Duration::from_secs(2);
    /// Give up after this many looks per connection (half a minute).
    const OUTPUT_ATTEMPTS: u32 = 15;

    /// Makes the AirPods the default output while they are connected, then switches back.
    #[derive(Default)]
    struct OutputSwitch {
        /// The default output before the switch.
        previous: Option<String>,
        /// The AirPods' output, once switched (or found already the default).
        switched_to: Option<String>,
        retry_at: Option<Instant>,
        attempts: u32,
    }

    impl OutputSwitch {
        fn update(&mut self, wanted: bool, device_name: &str, now: Instant) {
            if !wanted {
                self.switch_back();
                return;
            }
            if self.switched_to.is_some()
                || self.attempts >= OUTPUT_ATTEMPTS
                || self.retry_at.is_some_and(|at| now < at)
            {
                return;
            }
            self.attempts += 1;
            let airpods = match audio::output_named(device_name) {
                Ok(id) => id,
                Err(_) => {
                    // The output appears a moment after the connection.
                    self.retry_at = Some(now + OUTPUT_RETRY);
                    return;
                }
            };
            let current = audio::default_output().ok();
            if current.as_deref() != Some(airpods.as_str()) {
                if let Err(error) = audio::set_default_output(&airpods) {
                    log::warn!("Making the AirPods the default output failed: {error}");
                    self.retry_at = Some(now + OUTPUT_RETRY);
                    return;
                }
                log::info!("The AirPods are the default output now.");
            }
            self.previous = current.filter(|current| *current != airpods);
            self.switched_to = Some(airpods);
        }

        /// Switches back to the previous output, unless the user picked another one meanwhile.
        fn switch_back(&mut self) {
            self.retry_at = None;
            self.attempts = 0;
            let (Some(airpods), Some(previous)) = (self.switched_to.take(), self.previous.take()) else {
                self.previous = None;
                return;
            };
            let current = audio::default_output().ok();
            let user_changed = current.as_deref().is_some_and(|current| current != airpods && current != previous)
                && audio::output_active(&airpods);
            if user_changed || !audio::output_active(&previous) {
                return;
            }
            match audio::set_default_output(&previous) {
                Ok(()) => log::info!("Switched the default output back."),
                Err(error) => log::warn!("Switching the default output back failed: {error}"),
            }
        }
    }

    /// Low audio latency: a silent stream to the bound device while it is connected.
    #[derive(Default)]
    struct LowLatency {
        stream: Option<SilentStream>,
        retry_at: Option<Instant>,
        /// Logged once per connection, not every retry.
        warned: bool,
    }

    impl LowLatency {
        /// Opens or closes the stream as `wanted` says. Returns quickly when nothing changes.
        fn update(&mut self, wanted: bool, device_name: &str, now: Instant) {
            if self.stream.as_ref().is_some_and(|stream| !stream.is_alive()) {
                log::info!("The silent stream ended; opening it again later.");
                self.stream = None;
                self.retry_at = Some(now + STREAM_RETRY);
            }
            if !wanted {
                if self.stream.take().is_some() {
                    log::info!("Low audio latency: silent stream closed.");
                }
                self.retry_at = None;
                self.warned = false;
                return;
            }
            if self.stream.is_some() || self.retry_at.is_some_and(|at| now < at) {
                return;
            }
            match SilentStream::start(device_name) {
                Ok((stream, output)) => {
                    log::info!("Low audio latency: silent stream open on {output}.");
                    self.stream = Some(stream);
                    self.retry_at = None;
                    self.warned = false;
                }
                Err(error) => {
                    if !std::mem::replace(&mut self.warned, true) {
                        log::warn!("Low audio latency: cannot open the silent stream yet: {error}");
                    }
                    self.retry_at = Some(now + STREAM_RETRY);
                }
            }
        }
    }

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
        /// The bound device's classic Bluetooth connection.
        connected: bool,
        device_name: String,
        low_latency: LowLatency,
        resume: ResumeWindow,
        battery_alert: LowBatteryAlert,
        output_switch: OutputSwitch,
        /// The microphone was muted by us and must be unmuted.
        muted_mic: bool,
    }

    pub fn run(app: AppHandle, settings: Settings, runtime: Runtime, receiver: Receiver<Message>) {
        if let Err(error) = apd_windows::init() {
            log::error!("COM initialization failed: {error}");
        }
        let mut tracker = DeviceTracker::default();
        tracker.set_rssi_min(settings.rssi_min);
        tracker.set_ear_detection_mode(settings.ear_detection_mode);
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
            connected: false,
            device_name: String::new(),
            low_latency: LowLatency::default(),
            resume: ResumeWindow::default(),
            battery_alert: LowBatteryAlert::default(),
            output_switch: OutputSwitch::default(),
            muted_mic: false,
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
            self.low_latency.update(false, "", Instant::now());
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
                    self.connected = connected;
                    let events = self.tracker.set_connected(connected);
                    self.apply(events);
                    self.update_low_latency(Instant::now());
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
                    self.tracker.set_ear_detection_mode(settings.ear_detection_mode);
                    let address = self.settings.device_address;
                    self.settings = settings;
                    self.settings.device_address = address;
                    self.update_low_latency(Instant::now());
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
            self.update_low_latency(now);
            self.app.state::<AppState>().record_battery(&self.view.present());
        }

        fn on_wearing(&mut self, wearing: bool) {
            if self.settings.mute_mic_when_removed && !wearing {
                match audio::set_microphone_mute(&self.device_name, true) {
                    Ok(was_muted) => {
                        self.muted_mic = !was_muted;
                        log::info!("Microphone muted while the AirPods are off.");
                    }
                    Err(error) => log::warn!("Muting the microphone failed: {error}"),
                }
            } else if wearing {
                self.unmute_mic();
            }
            if !self.settings.automatic_ear_detection {
                return;
            }
            let now = Instant::now();
            let result = if wearing {
                let pending = self.resume.is_pending();
                if self.resume.resume(self.settings.resume_limit(), now) {
                    self.media.resume()
                } else {
                    if pending {
                        log::info!("Not resuming playback: it was paused too long ago.");
                    } else {
                        log::info!("Nothing to resume: ear detection did not pause anything.");
                    }
                    self.media.forget();
                    Ok(())
                }
            } else {
                self.resume.paused(now);
                self.media.pause()
            };
            if let Err(error) = result {
                log::warn!("Controlling media failed: {error}");
            }
        }

        /// Unmutes the microphone if we muted it; leaves a microphone the user muted alone.
        fn unmute_mic(&mut self) {
            if !std::mem::take(&mut self.muted_mic) {
                return;
            }
            match audio::set_microphone_mute(&self.device_name, false) {
                Ok(_) => log::info!("Microphone unmuted."),
                Err(error) => log::warn!("Unmuting the microphone failed: {error}"),
            }
        }

        /// Silent stream, default output and microphone follow the connection and the settings.
        fn update_low_latency(&mut self, now: Instant) {
            let usable = self.connected && !self.device_name.is_empty();
            self.low_latency.update(self.settings.low_audio_latency && usable, &self.device_name, now);
            self.output_switch.update(self.settings.auto_switch_output && usable, &self.device_name, now);
            if self.muted_mic && (!usable || !self.settings.mute_mic_when_removed) {
                self.unmute_mic();
            }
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
                    self.remember_name(&description.name);
                    log::info!("Bound device found: {} ({:#06x})", description.name, description.product_id);
                    let mut events = self.tracker.bind(description.product_id, &description.name);
                    self.connected = device.is_connected();
                    self.device_name.clone_from(&description.name);
                    events.extend(self.tracker.set_connected(self.connected));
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

        /// Gives AirPods bound by version 0.7, which kept no names, their name in the known list.
        fn remember_name(&self, name: &str) {
            let address = self.settings.device_address;
            let app = self.app.clone();
            let state = app.state::<AppState>();
            if state.settings().known_devices.iter().any(|device| device.address == address && !device.name.is_empty())
            {
                return;
            }
            if let Err(error) = state.update_settings(&app, |settings| {
                settings.remember(address, name);
            }) {
                log::warn!("Saving the device name failed: {error}");
            }
        }

        fn unbind(&mut self) {
            self.app.state::<AppState>().clear_battery_history();
            self.bound = None;
            self.battery_alert = LowBatteryAlert::default();
            self.resume = ResumeWindow::default();
            self.connected = false;
            // With the name still known, so a muted microphone can be unmuted.
            self.update_low_latency(Instant::now());
            self.device_name.clear();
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
                    TrackerEvent::Wearing(wearing) => self.on_wearing(wearing),
                }
            }
            self.publish();
        }

        fn publish(&mut self) {
            let presentation = self.view.present();
            let warnings = self.battery_alert.update(&presentation);
            if self.settings.low_battery_warning && !warnings.is_empty() {
                crate::notify::low_battery(&self.app, &presentation, &warnings);
            }
            publish(&self.app, presentation);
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
