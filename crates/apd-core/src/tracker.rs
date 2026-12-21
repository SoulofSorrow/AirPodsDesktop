//! Tracks the bound device: filters advertisements, keeps its state and reports transitions.

use std::time::Instant;

use crate::advertisement::{resolve_display_name, Advertisement, RawAdvertisement, State};
use crate::model::Model;
use crate::state_manager::{Intervals, StateManager};
use crate::trackers::{EarDetectionMode, EarDetectionTracker, Lid, LidTracker, WearingSettle};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackerEvent {
    /// The state of the bound device changed.
    StateUpdated(State),
    /// The bound device is no longer advertising, or its connection dropped.
    Disconnected,
    /// The case lid opened (`true`) or closed (`false`).
    LidToggled(bool),
    /// The user put the AirPods on (`true`) or took them off (`false`), as the ear detection
    /// mode defines it.
    Wearing(bool),
}

/// Everything known about the bound device, independent of how advertisements arrive.
#[derive(Debug)]
pub struct DeviceTracker {
    state_manager: StateManager,
    lid: LidTracker,
    ear_detection: EarDetectionTracker,
    wearing: WearingSettle,
    bound_model: Model,
    device_name: String,
    connected: bool,
}

impl DeviceTracker {
    #[must_use]
    pub fn new(intervals: Intervals, now: Instant) -> Self {
        Self {
            state_manager: StateManager::new(intervals, now),
            lid: LidTracker::default(),
            ear_detection: EarDetectionTracker::default(),
            wearing: WearingSettle::default(),
            bound_model: Model::Unknown,
            device_name: String::new(),
            connected: false,
        }
    }

    #[must_use]
    pub fn current_state(&self) -> Option<&State> {
        self.state_manager.current_state()
    }

    #[must_use]
    pub fn is_connected(&self) -> bool {
        self.connected
    }

    pub fn set_rssi_min(&mut self, rssi_min: i16) {
        self.state_manager.set_rssi_min(rssi_min);
    }

    pub fn set_ear_detection_mode(&mut self, mode: EarDetectionMode) {
        self.ear_detection.set_mode(mode);
        self.wearing.reset();
    }

    /// Binds a device. `product_id` is its classic Bluetooth product id, `name` its Bluetooth name.
    pub fn bind(&mut self, product_id: u16, name: &str) -> Vec<TrackerEvent> {
        let events = self.unbind();
        self.bound_model = Model::from_id(product_id);
        // Windows names unknown devices after the adapter, e.g. "Bluetooth Headset".
        self.device_name = if name.contains("Bluetooth") { String::new() } else { name.to_owned() };
        events
    }

    /// Forgets the bound device.
    pub fn unbind(&mut self) -> Vec<TrackerEvent> {
        let mut events = Vec::new();
        if self.state_manager.disconnect() {
            events.push(TrackerEvent::Disconnected);
        }
        self.bound_model = Model::Unknown;
        self.device_name.clear();
        self.connected = false;
        self.lid.reset();
        self.ear_detection.reset();
        self.wearing.reset();
        events
    }

    /// The classic Bluetooth connection of the bound device changed.
    pub fn set_connected(&mut self, connected: bool) -> Vec<TrackerEvent> {
        let was_connected = std::mem::replace(&mut self.connected, connected);
        let mut events = Vec::new();
        if was_connected && !connected {
            if self.state_manager.disconnect() {
                events.push(TrackerEvent::Disconnected);
            }
            // The AirPods drop the connection when the lid closes, before the closed lid is
            // advertised. Forget the last lid state so the next opening always shows the popup.
            self.lid.reset();
            self.ear_detection.reset();
            self.wearing.reset();
        }
        events
    }

    pub fn on_advertisement(&mut self, raw: &RawAdvertisement, now: Instant) -> Vec<TrackerEvent> {
        let Some(adv) = Advertisement::parse(raw) else {
            return Vec::new();
        };
        if !self.connected {
            log::trace!("AirPods advertisement received, but the bound device is disconnected.");
            return Vec::new();
        }
        if self.bound_model != Model::Unknown && adv.state().model != self.bound_model {
            log::trace!("Ignore advertisement for a model other than the bound device.");
            return Vec::new();
        }
        log::trace!("Advertisement: {}, RSSI {}", adv.desensitized_hex(), adv.rssi());

        let Some(mut update) = self.state_manager.on_advertisement(adv, now) else {
            return Vec::new();
        };
        update.new_state.display_name = resolve_display_name(&self.device_name, update.new_state.model);

        let mut events = vec![TrackerEvent::StateUpdated(update.new_state.clone())];
        let old_lid = update.old_state.as_ref().map(Lid::of);
        if let Some(opened) = self.lid.update(old_lid, Lid::of(&update.new_state), now) {
            events.push(TrackerEvent::LidToggled(opened));
        }
        // Compared against the tracker rather than the old state: the state is dropped when the
        // device is lost, and the next update would otherwise start without a baseline.
        if let Some(wearing) = self.ear_detection.update(&update.new_state) {
            let pods = &update.new_state.pods;
            log::info!(
                "Ear detection sees: left in ear: {}, right in ear: {}.",
                pods.left.is_in_ear,
                pods.right.is_in_ear
            );
            self.wearing.change(wearing, now);
        }
        events.extend(self.settled_wearing(now));
        events
    }

    /// Call about once a second.
    pub fn tick(&mut self, now: Instant) -> Vec<TrackerEvent> {
        if self.state_manager.tick(now) {
            self.lid.on_lost(now);
            return vec![TrackerEvent::Disconnected];
        }
        self.settled_wearing(now).into_iter().collect()
    }

    fn settled_wearing(&mut self, now: Instant) -> Option<TrackerEvent> {
        let wearing = self.wearing.poll(now)?;
        log::info!("Ear detection: {}.", if wearing { "AirPods on" } else { "AirPods off" });
        Some(TrackerEvent::Wearing(wearing))
    }
}

impl Default for DeviceTracker {
    fn default() -> Self {
        Self::new(Intervals::default(), Instant::now())
    }
}
