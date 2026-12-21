//! Turns consecutive states into lid and in-ear transitions.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::advertisement::State;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lid {
    Opened,
    Closed,
    /// At least one pod is out of the case, so the lid is not advertised.
    Unobservable,
}

impl Lid {
    #[must_use]
    pub fn of(state: &State) -> Self {
        if !state.case_box.is_both_pods_in_case {
            Self::Unobservable
        } else if state.case_box.is_lid_opened {
            Self::Opened
        } else {
            Self::Closed
        }
    }
}

/// Decides whether the case lid opened or closed between two states.
///
/// The state is dropped after ten seconds without advertisements, which also happens while the
/// lid stays open. The first state after such a gap has no previous state, so it used to count
/// as a fresh opening and reopened the popup (upstream issue #233). Remembering the last lid
/// state for a while after the device was lost tells those gaps apart from a real opening. The
/// memory is reset when the Bluetooth connection drops or another device is bound, because the
/// lid can close without being advertised then.
#[derive(Debug, Default)]
pub struct LidTracker {
    last_lid: Option<Lid>,
    lost_at: Option<Instant>,
}

impl LidTracker {
    /// How long the last seen lid state is trusted after the device was lost.
    pub const MEMORY: Duration = Duration::from_secs(60);

    /// Returns `Some(true)` when the lid was seen opening, `Some(false)` when it was seen
    /// closing. `old_lid` is `None` for the first state after the device was lost or bound.
    pub fn update(&mut self, old_lid: Option<Lid>, new_lid: Lid, now: Instant) -> Option<bool> {
        let mut previous = old_lid;
        if previous.is_none() {
            if let (Some(last), Some(lost_at)) = (self.last_lid, self.lost_at) {
                if now.saturating_duration_since(lost_at) <= Self::MEMORY {
                    previous = Some(last);
                }
            }
        }
        self.last_lid = Some(new_lid);
        self.lost_at = None;

        if new_lid == Lid::Opened && previous != Some(Lid::Opened) {
            return Some(true);
        }
        // A closed lid is only reported against a known earlier state, so that the first state
        // after binding does not hide a popup opened from the tray.
        if new_lid == Lid::Closed && previous.is_some() && previous != Some(Lid::Closed) {
            return Some(false);
        }
        None
    }

    pub fn on_lost(&mut self, now: Instant) {
        self.lost_at = Some(now);
    }

    pub fn reset(&mut self) {
        self.last_lid = None;
        self.lost_at = None;
    }
}

/// Which AirPods must be in the ears for "wearing".
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EarDetectionMode {
    /// Both AirPods: taking one out pauses. Does nothing while only one is worn.
    #[default]
    BothPods,
    /// At least one AirPod: works with a single AirPod; pauses when the last one comes out.
    AnyPod,
}

impl EarDetectionMode {
    #[must_use]
    pub fn is_wearing(self, state: &State) -> bool {
        let (left, right) = (state.pods.left.is_in_ear, state.pods.right.is_in_ear);
        match self {
            Self::BothPods => left && right,
            Self::AnyPod => left || right,
        }
    }
}

/// Reports when the user puts the AirPods on or takes them off. Remembers the last value across
/// state updates, so that a transition is still detected after the state was dropped and created
/// again (upstream issue #86).
#[derive(Debug, Default)]
pub struct EarDetectionTracker {
    mode: EarDetectionMode,
    last_wearing: Option<bool>,
}

impl EarDetectionTracker {
    /// Changing the mode starts over, so the switch itself never pauses or resumes.
    pub fn set_mode(&mut self, mode: EarDetectionMode) {
        if self.mode != mode {
            self.mode = mode;
            self.last_wearing = None;
        }
    }

    /// Returns the new value when "wearing" changed.
    pub fn update(&mut self, state: &State) -> Option<bool> {
        let wearing = self.mode.is_wearing(state);
        let changed = self.last_wearing.is_some_and(|last| last != wearing);
        self.last_wearing = Some(wearing);
        changed.then_some(wearing)
    }

    pub fn reset(&mut self) {
        self.last_wearing = None;
    }
}

/// How long a new wearing value must hold before it counts. The two AirPods advertise in turn,
/// and a report that is a moment old can contradict the other one; closing the lid also sends a
/// few such reports.
pub const WEARING_SETTLE: Duration = Duration::from_secs(1);

/// Reports a wearing change only after it held for [`WEARING_SETTLE`], so that reports flipping
/// back and forth within a second neither pause nor resume playback.
#[derive(Debug, Default)]
pub struct WearingSettle {
    reported: Option<bool>,
    pending: Option<(bool, Instant)>,
}

impl WearingSettle {
    /// A raw wearing change from [`EarDetectionTracker::update`].
    pub fn change(&mut self, wearing: bool, now: Instant) {
        let reported = *self.reported.get_or_insert(!wearing);
        if wearing == reported {
            self.pending = None;
        } else if self.pending.is_none_or(|(pending, _)| pending != wearing) {
            self.pending = Some((wearing, now));
        }
    }

    /// The new value once it held long enough.
    pub fn poll(&mut self, now: Instant) -> Option<bool> {
        let (wearing, since) = self.pending?;
        if now.saturating_duration_since(since) < WEARING_SETTLE {
            return None;
        }
        self.pending = None;
        self.reported = Some(wearing);
        Some(wearing)
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Decides whether playback paused by ear detection may resume: not when it was paused longer
/// ago than the limit, so putting the AirPods on in the evening does not restart the morning's
/// podcast.
#[derive(Debug, Default)]
pub struct ResumeWindow {
    paused_at: Option<Instant>,
}

impl ResumeWindow {
    pub fn paused(&mut self, now: Instant) {
        self.paused_at = Some(now);
    }

    /// Whether ear detection paused playback that has not been resumed or dropped yet.
    #[must_use]
    pub fn is_pending(&self) -> bool {
        self.paused_at.is_some()
    }

    /// Whether to resume now; `None` means no limit. Ends the pause either way.
    pub fn resume(&mut self, limit: Option<Duration>, now: Instant) -> bool {
        match (self.paused_at.take(), limit) {
            (None, _) => false,
            (Some(_), None) => true,
            (Some(paused_at), Some(limit)) => now.saturating_duration_since(paused_at) <= limit,
        }
    }
}
