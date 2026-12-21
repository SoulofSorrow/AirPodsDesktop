//! Quick Connect: asks Windows to reconnect a paired Bluetooth audio device, on a tray click or
//! when playback starts. This is the state machine only; the caller runs the blocking work the
//! returned [`Action`]s ask for and feeds the results back.

use std::time::{Duration, Instant};

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Disabled,
    /// No device is configured.
    NoDevice,
    /// The device is configured but has no audio endpoint right now.
    DeviceUnavailable,
    AlreadyConnected,
    /// The request is under way, or Windows accepted it and the endpoint is not up yet.
    RequestStarted,
    Failed,
    Connected,
    TimedOut,
}

/// A paired Bluetooth device with an audio endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDevice {
    /// Container id as `{GUID}`.
    pub id: String,
    pub name: String,
    pub connected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// List the devices and, unless the device is connected or missing, request a reconnect.
    /// Report the result with [`QuickConnect::on_request_finished`].
    Start { device_id: String },
    /// Show the outcome to the user.
    Notify { outcome: Outcome, device_name: String },
    /// Stop watching endpoint state changes.
    StopObserving,
}

/// Result of the work behind [`Action::Start`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestResult {
    pub device_name: String,
    /// `DeviceUnavailable`, `AlreadyConnected`, `RequestStarted` (Windows accepted) or `Failed`.
    pub outcome: Outcome,
}

/// Container ids arrive as `{GUID}` or bare, in either case.
#[must_use]
pub fn normalize_id(id: &str) -> String {
    let id = id.trim();
    let id = id.strip_prefix('{').and_then(|id| id.strip_suffix('}')).unwrap_or(id);
    id.to_ascii_lowercase()
}

#[derive(Debug)]
struct Pending {
    device_id: String,
    device_name: String,
    deadline: Instant,
}

#[derive(Debug)]
pub struct QuickConnect {
    enabled: bool,
    auto_connect: bool,
    device_id: String,
    playback_active: bool,
    /// The current request was started by playback.
    automatic: bool,
    /// The user clicked while an automatic request ran, so its outcome is no longer silent.
    manual_joined: bool,
    next_auto_retry: Option<Instant>,
    /// Device of the request whose blocking work is running.
    running: Option<String>,
    connected_during_request: bool,
    pending: Option<Pending>,
    /// Names from the last device list, for messages while a request runs.
    devices: Vec<AudioDevice>,
    resolve_timeout: Duration,
    retry_cooldown: Duration,
}

impl Default for QuickConnect {
    fn default() -> Self {
        Self::new(Self::RESOLVE_TIMEOUT, Self::RETRY_COOLDOWN)
    }
}

impl QuickConnect {
    /// How long to wait for the endpoint after Windows accepted the reconnect.
    pub const RESOLVE_TIMEOUT: Duration = Duration::from_secs(10);
    /// After a failed automatic attempt, playback must start again after this long to retry.
    pub const RETRY_COOLDOWN: Duration = Duration::from_secs(30);

    #[must_use]
    pub fn new(resolve_timeout: Duration, retry_cooldown: Duration) -> Self {
        Self {
            enabled: false,
            auto_connect: false,
            device_id: String::new(),
            playback_active: false,
            automatic: false,
            manual_joined: false,
            next_auto_retry: None,
            running: None,
            connected_during_request: false,
            pending: None,
            devices: Vec::new(),
            resolve_timeout,
            retry_cooldown,
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_auto_connect(&mut self, enabled: bool) {
        self.auto_connect = enabled;
        if !enabled {
            self.playback_active = false;
        }
    }

    pub fn set_device_id(&mut self, id: &str) {
        id.clone_into(&mut self.device_id);
    }

    pub fn set_devices(&mut self, devices: Vec<AudioDevice>) {
        self.devices = devices;
    }

    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.pending.is_some() || self.running.is_some()
    }

    fn name_of(&self, id: &str) -> String {
        let id = normalize_id(id);
        self.devices
            .iter()
            .find(|device| normalize_id(&device.id) == id)
            .map(|device| device.name.clone())
            .unwrap_or_default()
    }

    /// A tray click.
    pub fn request(&mut self, now: Instant) -> Vec<Action> {
        self.request_from(false, now)
    }

    /// A keyboard shortcut: connects even when tray clicks do not, because the user set the
    /// shortcut for exactly this.
    pub fn request_by_shortcut(&mut self, now: Instant) -> Vec<Action> {
        let enabled = std::mem::replace(&mut self.enabled, true);
        let actions = self.request_from(false, now);
        self.enabled = enabled;
        actions
    }

    fn request_from(&mut self, automatic: bool, now: Instant) -> Vec<Action> {
        let mut actions = Vec::new();
        if !automatic && self.is_busy() {
            self.manual_joined = true;
        }
        // A click while work is under way always answers with progress.
        if let Some(pending) = &self.pending {
            let name = pending.device_name.clone();
            self.notify(&mut actions, Outcome::RequestStarted, name, now);
            return actions;
        }
        if let Some(running) = self.running.clone() {
            let name = self.name_of(&running);
            self.notify(&mut actions, Outcome::RequestStarted, name, now);
            return actions;
        }
        if !automatic && !self.enabled {
            self.notify(&mut actions, Outcome::Disabled, String::new(), now);
            return actions;
        }
        if self.device_id.is_empty() {
            self.notify(&mut actions, Outcome::NoDevice, String::new(), now);
            return actions;
        }

        self.running = Some(self.device_id.clone());
        self.automatic = automatic;
        self.manual_joined = !automatic;
        self.connected_during_request = false;
        actions.push(Action::Start { device_id: self.device_id.clone() });
        actions
    }

    /// Playback state from the playback monitor. Starting playback connects the device when
    /// automatic connection is on.
    pub fn on_playback(&mut self, playing: bool, now: Instant) -> Vec<Action> {
        let started = playing && !self.playback_active;
        self.playback_active = playing;
        let cooling_down = self.next_auto_retry.is_some_and(|retry| now < retry);
        if !started || !self.auto_connect || self.device_id.is_empty() || self.is_busy() || cooling_down {
            return Vec::new();
        }
        self.request_from(true, now)
    }

    pub fn on_request_finished(&mut self, result: RequestResult, now: Instant) -> Vec<Action> {
        let mut actions = Vec::new();
        let Some(device_id) = self.running.take() else {
            return actions;
        };
        if result.outcome == Outcome::RequestStarted {
            if std::mem::take(&mut self.connected_during_request) {
                actions.push(Action::StopObserving);
                self.notify(&mut actions, Outcome::Connected, result.device_name, now);
                return actions;
            }
            self.pending = Some(Pending {
                device_id,
                device_name: result.device_name.clone(),
                deadline: now + self.resolve_timeout,
            });
        }
        self.connected_during_request = false;
        self.notify(&mut actions, result.outcome, result.device_name, now);
        actions
    }

    /// An audio endpoint of a device came up or went away.
    pub fn on_endpoint_state(&mut self, id: &str, connected: bool, now: Instant) -> Vec<Action> {
        let id = normalize_id(id);
        if connected && self.running.as_deref().is_some_and(|running| normalize_id(running) == id) {
            self.connected_during_request = true;
            return Vec::new();
        }
        match &self.pending {
            Some(pending) if connected && normalize_id(&pending.device_id) == id => {
                self.complete(Outcome::Connected, now)
            }
            _ => Vec::new(),
        }
    }

    /// Ends a request whose endpoint did not come up in time.
    pub fn tick(&mut self, now: Instant) -> Vec<Action> {
        match &self.pending {
            Some(pending) if now >= pending.deadline => self.complete(Outcome::TimedOut, now),
            _ => Vec::new(),
        }
    }

    /// When [`Self::tick`] has something to do next.
    #[must_use]
    pub fn deadline(&self) -> Option<Instant> {
        self.pending.as_ref().map(|pending| pending.deadline)
    }

    fn complete(&mut self, outcome: Outcome, now: Instant) -> Vec<Action> {
        let mut actions = vec![Action::StopObserving];
        if let Some(pending) = self.pending.take() {
            self.notify(&mut actions, outcome, pending.device_name, now);
        }
        actions
    }

    fn notify(&mut self, actions: &mut Vec<Action>, outcome: Outcome, device_name: String, now: Instant) {
        // An automatic check of a connected device must not open the battery window.
        let silent = self.automatic && !self.manual_joined && outcome == Outcome::AlreadyConnected;
        if self.automatic && matches!(outcome, Outcome::Failed | Outcome::TimedOut | Outcome::DeviceUnavailable) {
            self.next_auto_retry = Some(now + self.retry_cooldown);
        }
        if outcome != Outcome::RequestStarted {
            self.automatic = false;
        }
        if !silent {
            actions.push(Action::Notify { outcome, device_name });
        }
    }
}

/// Turns raw playback samples into "playing" and "stopped", ignoring short silences between
/// tracks and samples that could not be read.
#[derive(Debug)]
pub struct PlaybackDebouncer {
    playing: bool,
    last_sound: Option<Instant>,
    silence: Duration,
}

impl Default for PlaybackDebouncer {
    fn default() -> Self {
        Self::new(Self::SILENCE)
    }
}

impl PlaybackDebouncer {
    /// Silence this long counts as stopped.
    pub const SILENCE: Duration = Duration::from_millis(1500);
    /// How often the caller samples.
    pub const POLL_INTERVAL: Duration = Duration::from_millis(250);

    #[must_use]
    pub fn new(silence: Duration) -> Self {
        Self { playing: false, last_sound: None, silence }
    }

    /// A sample: `Some(true)` when some other app plays audio, `None` when unreadable. Returns the
    /// new state when it changed.
    pub fn sample(&mut self, activity: Option<bool>, now: Instant) -> Option<bool> {
        let activity = activity?;
        if activity {
            self.last_sound = Some(now);
        }
        let recent = self.last_sound.is_some_and(|last| now.duration_since(last) < self.silence);
        let next = activity || (self.playing && recent);
        (next != self.playing).then(|| {
            self.playing = next;
            next
        })
    }
}
