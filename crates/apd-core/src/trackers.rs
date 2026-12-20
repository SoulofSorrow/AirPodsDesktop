//! Turns consecutive states into lid and in-ear transitions.

use std::time::{Duration, Instant};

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

/// Remembers the last "both pods in ear" value across state updates, so that a transition is
/// still detected after the state was dropped and created again (upstream issue #86).
#[derive(Debug, Default)]
pub struct EarDetectionTracker {
    last_both_in_ear: Option<bool>,
}

impl EarDetectionTracker {
    /// Returns the new value when "both pods in ear" changed.
    pub fn update(&mut self, state: &State) -> Option<bool> {
        let both_in_ear = state.pods.left.is_in_ear && state.pods.right.is_in_ear;
        let changed = self.last_both_in_ear.is_some_and(|last| last != both_in_ear);
        self.last_both_in_ear = Some(both_in_ear);
        changed.then_some(both_in_ear)
    }

    pub fn reset(&mut self) {
        self.last_both_in_ear = None;
    }
}
