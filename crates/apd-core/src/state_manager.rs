//! Merges the advertisements of both earbuds into one device state.
//!
//! AirPods use random non-resolvable addresses, so a device cannot be recognised by its address.
//! The heuristics below decide whether an advertisement most likely comes from the bound device:
//! signal strength, battery plausibility against what was seen before, and the model.
//!
//! Time is passed in, so the logic is deterministic: call [`StateManager::tick`] regularly (about
//! once a second) to expire stale reports.

use std::time::{Duration, Instant};

use crate::advertisement::{AdvState, Advertisement, State, RSSI_UNAVAILABLE};
use crate::model::{Model, Side, Sides};

/// Broadcast batteries come in 10 % steps. Adjacent steps can differ between the pods; larger
/// differences cannot be one current state.
const MAX_BATTERY_STEP: i16 = 10;
/// A source needs this much more signal to replace a conflicting one.
const STRONGER_SOURCE_DB: i16 = 10;
const MAX_PLAUSIBLE_RSSI_DIFF: i16 = 50;

/// How much newer the other pod's report may be before a pod's own in-ear bit counts as stale.
const OWN_REPORT_MAX_LAG: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct Intervals {
    /// How long the whole device may stay silent before it is reported lost.
    pub lost: Duration,
    /// How long one side may stay silent before its cached advertisement is dropped.
    pub state_reset: Duration,
}

impl Default for Intervals {
    fn default() -> Self {
        Self { lost: Duration::from_secs(10), state_reset: Duration::from_secs(10) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateEvent {
    pub old_state: Option<State>,
    pub new_state: State,
}

#[derive(Debug)]
pub struct StateManager {
    intervals: Intervals,
    adv: Sides<Option<(Advertisement, Instant)>>,
    /// Outlives `adv`: a side that goes quiet loses its cached advertisement after
    /// `state_reset`, but its address stays valid until the device disconnects.
    known_address: Sides<Option<u64>>,
    cached_state: Option<State>,
    rssi_min: i16,
    /// When the lost timeout started counting: construction or the last accepted advertisement.
    lost_since: Instant,
}

fn battery_diff(lhs: Option<u8>, rhs: Option<u8>) -> i16 {
    match (lhs, rhs) {
        (Some(lhs), Some(rhs)) => (i16::from(lhs) - i16::from(rhs)).abs(),
        _ => 0,
    }
}

fn has_conflicting_pod_batteries(lhs: &State, rhs: &State) -> bool {
    let conflicts = |a: Option<u8>, b: Option<u8>| a.is_some() && b.is_some() && battery_diff(a, b) > MAX_BATTERY_STEP;
    conflicts(lhs.pods.left.battery.value(), rhs.pods.left.battery.value())
        || conflicts(lhs.pods.right.battery.value(), rhs.pods.right.battery.value())
}

/// The first packet can come from a weaker source even when both pods are reported. A clear
/// signal advantage and both pod readings are needed to replace that source. An unavailable RSSI
/// carries no distance, so it can never prove an advantage.
fn is_stronger_complete_report(candidate: &Advertisement, cached: &Advertisement) -> bool {
    if candidate.rssi() == RSSI_UNAVAILABLE || cached.rssi() == RSSI_UNAVAILABLE {
        return false;
    }
    let pods = &candidate.state().pods;
    pods.left.battery.available()
        && pods.right.battery.available()
        && candidate.rssi() >= cached.rssi() + STRONGER_SOURCE_DB
}

impl StateManager {
    #[must_use]
    pub fn new(intervals: Intervals, now: Instant) -> Self {
        Self {
            intervals,
            adv: Sides::default(),
            known_address: Sides::default(),
            cached_state: None,
            rssi_min: i16::MAX,
            lost_since: now,
        }
    }

    #[must_use]
    pub fn current_state(&self) -> Option<&State> {
        self.cached_state.as_ref()
    }

    pub fn set_rssi_min(&mut self, rssi_min: i16) {
        self.rssi_min = rssi_min;
    }

    /// Returns the new state if the advertisement was accepted and changed it.
    pub fn on_advertisement(&mut self, adv: Advertisement, now: Instant) -> Option<UpdateEvent> {
        if !self.is_possible_desired_adv(&adv) {
            log::trace!("This advertisement may not be broadcast from the bound device.");
            return None;
        }
        self.update_adv(adv, now);
        self.update_state()
    }

    /// Forgets everything, including the known addresses. Returns whether a state was dropped.
    pub fn disconnect(&mut self) -> bool {
        log::info!("StateManager: Disconnect.");
        let discarded = self.reset_all();
        self.known_address = Sides::default();
        discarded
    }

    /// Expires stale reports. Returns `true` when the device was lost and its state dropped.
    pub fn tick(&mut self, now: Instant) -> bool {
        for side in [Side::Left, Side::Right] {
            let stale = self
                .adv
                .get(side)
                .as_ref()
                .is_some_and(|(_, at)| now.saturating_duration_since(*at) >= self.intervals.state_reset);
            if stale {
                log::info!("StateManager: Side {side:?} went quiet, dropping its report.");
                *self.adv.get_mut(side) = None;
            }
        }

        if now.saturating_duration_since(self.lost_since) < self.intervals.lost {
            return false;
        }
        self.lost_since = now;
        if self.cached_state.is_some() {
            log::info!("StateManager: Device is lost.");
        }
        self.reset_all()
    }

    fn reset_all(&mut self) -> bool {
        self.adv = Sides::default();
        self.cached_state.take().is_some()
    }

    fn is_known_address(&self, address: u64) -> bool {
        self.known_address.left == Some(address) || self.known_address.right == Some(address)
    }

    fn is_possible_desired_adv(&self, adv: &Advertisement) -> bool {
        let state = adv.state();
        let last_adv = self.adv.get(adv.side()).as_ref().map(|(adv, _)| adv);
        let last_another_adv = self.adv.get(adv.side().other()).as_ref().map(|(adv, _)| adv);

        // The RSSI floor keeps us from locking onto a stranger's AirPods. Weak advertisements
        // from an address we already track are still ours; rejecting them would drop in-ear
        // changes and starve the lost timeout while the pods are merely far away.
        let adv_rssi = adv.rssi();
        if adv_rssi < self.rssi_min && !self.is_known_address(adv.address()) {
            log::trace!("Rejected: RSSI {adv_rssi} below the limit {}.", self.rssi_min);
            return false;
        }

        let is_plausible_rssi_diff = |cached_rssi: i16| {
            adv_rssi == RSSI_UNAVAILABLE
                || cached_rssi == RSSI_UNAVAILABLE
                || (adv_rssi - cached_rssi).abs() <= MAX_PLAUSIBLE_RSSI_DIFF
        };
        let has_different_model = |cached: Option<&Advertisement>| {
            cached.is_some_and(|cached| {
                let cached_model = cached.state().model;
                cached_model != Model::Unknown && state.model != Model::Unknown && cached_model != state.model
            })
        };
        if has_different_model(last_adv) || has_different_model(last_another_adv) {
            log::trace!("Rejected: model does not match the cached state.");
            return false;
        }

        if let Some(last) = last_adv.filter(|last| last.address() != adv.address()) {
            let last_state = last.state();

            // A different source must not erase a selected pod reading while that source is
            // still fresh, or a partial report could let an unrelated pod replace the pair.
            if (last_state.pods.left.battery.available() && !state.pods.left.battery.available())
                || (last_state.pods.right.battery.available() && !state.pods.right.battery.available())
            {
                log::trace!("Rejected: another source would erase a selected pod battery.");
                return false;
            }

            let left_diff = battery_diff(state.pods.left.battery.value(), last_state.pods.left.battery.value());
            let right_diff = battery_diff(state.pods.right.battery.value(), last_state.pods.right.battery.value());
            let case_diff = battery_diff(state.case_box.battery.value(), last_state.case_box.battery.value());
            // A clearly stronger complete source can also recover from a wrong startup choice.
            if (left_diff > MAX_BATTERY_STEP || right_diff > MAX_BATTERY_STEP || case_diff > MAX_BATTERY_STEP)
                && !is_stronger_complete_report(adv, last)
            {
                log::trace!("Rejected: battery difference l={left_diff} r={right_diff} c={case_diff}.");
                return false;
            }

            if !is_plausible_rssi_diff(last.rssi()) {
                log::trace!("Rejected: RSSI differs too much from the same side.");
                return false;
            }
            log::debug!("Address changed, but it might still be the same device.");
        }

        if let Some(another) = last_another_adv {
            if has_conflicting_pod_batteries(state, another.state()) {
                if is_stronger_complete_report(adv, another) {
                    return true;
                }
                log::trace!("Rejected: conflicting battery reports from another source.");
                return false;
            }
            if !is_plausible_rssi_diff(another.rssi()) {
                log::trace!("Rejected: RSSI differs too much from the other side.");
                return false;
            }
        }
        true
    }

    fn update_adv(&mut self, adv: Advertisement, now: Instant) {
        self.lost_since = now;

        let side = adv.side();
        let peer = self.adv.get_mut(side.other());
        let replace_peer = peer.as_ref().is_some_and(|(peer_adv, _)| {
            has_conflicting_pod_batteries(adv.state(), peer_adv.state()) && is_stronger_complete_report(&adv, peer_adv)
        });
        if replace_peer {
            // Do not keep using the discarded source for fields missing from the replacement.
            *peer = None;
        }
        *self.known_address.get_mut(side) = Some(adv.address());
        *self.adv.get_mut(side) = Some((adv, now));
    }

    fn update_state(&mut self) -> Option<UpdateEvent> {
        let empty = AdvState { state: State::default(), side: Side::Left };
        let left = self.adv.left.as_ref().map(|(adv, at)| (adv.adv_state(), Some(*at))).unwrap_or((&empty, None));
        let right = self.adv.right.as_ref().map(|(adv, at)| (adv.adv_state(), Some(*at))).unwrap_or((&empty, None));

        // Takes the field from the side that has it, or from the newer report if both have it.
        let pick = |available: &dyn Fn(&State) -> bool| -> &State {
            match (available(&left.0.state), available(&right.0.state)) {
                (true, true) => {
                    if left.1 > right.1 {
                        &left.0.state
                    } else {
                        &right.0.state
                    }
                }
                (true, false) => &left.0.state,
                _ => &right.0.state,
            }
        };

        let model_source = pick(&|state| state.model != Model::Unknown);
        let mut new_state = State {
            model: model_source.model,
            color: model_source.color,
            pods: crate::advertisement::PodsState {
                left: pick(&|state| state.pods.left.battery.available()).pods.left.clone(),
                right: pick(&|state| state.pods.right.battery.available()).pods.right.clone(),
            },
            case_box: pick(&|state| state.case_box.battery.available()).case_box.clone(),
            display_name: String::new(),
        };
        // A pod's bit for itself is current; the bit it sends for the other pod can be old. A pod
        // lying in the case keeps saying the worn one is out, so take each pod's in-ear flag from
        // its own report, unless the other report is clearly newer (the pod stopped advertising).
        let own_in_ear = |own: (&AdvState, Option<Instant>), other: Option<Instant>, in_ear: fn(&State) -> bool| {
            let own_at = own.1?;
            let fresh = other.is_none_or(|other_at| other_at.saturating_duration_since(own_at) <= OWN_REPORT_MAX_LAG);
            fresh.then(|| in_ear(&own.0.state))
        };
        if let Some(in_ear) = own_in_ear(left, right.1, |state| state.pods.left.is_in_ear) {
            new_state.pods.left.is_in_ear = in_ear;
        }
        if let Some(in_ear) = own_in_ear(right, left.1, |state| state.pods.right.is_in_ear) {
            new_state.pods.right.is_in_ear = in_ear;
        }

        if self.cached_state.as_ref() == Some(&new_state) {
            return None;
        }
        let old_state = self.cached_state.replace(new_state.clone());
        Some(UpdateEvent { old_state, new_state })
    }
}
