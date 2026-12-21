mod common;

use std::time::{Duration, Instant};

use apd_core::trackers::EarDetectionTracker;
use apd_core::{Advertisement, Intervals, RawAdvertisement, Side, StateManager, UpdateEvent};
use common::*;

/// A clock that only moves when told to.
struct Clock(Instant);

impl Clock {
    fn new() -> Self {
        Self(Instant::now())
    }

    fn now(&mut self) -> Instant {
        // Advertisements a few milliseconds apart, like in the captures.
        self.0 += Duration::from_millis(1);
        self.0
    }

    fn advance(&mut self, duration: Duration) -> Instant {
        self.0 += duration;
        self.0
    }
}

struct Harness {
    clock: Clock,
    manager: StateManager,
}

impl Harness {
    fn new() -> Self {
        Self::with_intervals(Intervals::default())
    }

    fn with_intervals(intervals: Intervals) -> Self {
        let mut clock = Clock::new();
        let mut manager = StateManager::new(intervals, clock.now());
        manager.set_rssi_min(-80);
        Self { clock, manager }
    }

    fn feed(&mut self, raw: &RawAdvertisement) -> Option<UpdateEvent> {
        let now = self.clock.now();
        self.manager.on_advertisement(Advertisement::parse(raw).expect("valid packet"), now)
    }

    /// Lets time pass with the timers running, like a sleep in the C++ tests.
    fn idle(&mut self, duration: Duration) {
        let now = self.clock.advance(duration);
        self.manager.tick(now);
    }

    fn battery(&self, side: Side) -> Option<u8> {
        let state = self.manager.current_state().expect("state");
        match side {
            Side::Left => state.pods.left.battery.value(),
            Side::Right => state.pods.right.battery.value(),
        }
    }
}

fn with_status(mut raw: RawAdvertisement, status: u8) -> RawAdvertisement {
    raw.apple_data[5] = status;
    raw
}

#[test]
fn filters_duplicate_and_weak_advertisements() {
    let mut h = Harness::new();
    let first = h.feed(&default_adv(0x1234, -45, Side::Left)).expect("first update");
    assert!(first.old_state.is_none());
    assert!(h.feed(&default_adv(0x1234, -45, Side::Left)).is_none());
    assert!(h.feed(&adv(0x5678, -90, Side::Left, 7, 7, 5, AIRPODS_PRO_2)).is_none());
    assert_eq!(h.battery(Side::Left), Some(80));
}

#[test]
fn accepts_weak_advertisement_from_tracked_address() {
    let mut h = Harness::new();
    let first = h.feed(&trace_adv(0xAAAA, -76, 0x2b, 0x88, 0x8f)).expect("first");
    assert!(first.new_state.pods.left.is_in_ear && first.new_state.pods.right.is_in_ear);

    let weak = h.feed(&trace_adv(0xAAAA, -88, 0x23, 0x88, 0x8f)).expect("weak from tracked address");
    let old = weak.old_state.expect("old state");
    assert!(old.pods.left.is_in_ear && old.pods.right.is_in_ear);
    assert!(weak.new_state.pods.left.is_in_ear && !weak.new_state.pods.right.is_in_ear);

    // An unknown address still has to pass the RSSI floor...
    assert!(h.feed(&trace_adv(0xBBBB, -88, 0x2b, 0x88, 0x8f)).is_none());
    assert!(!h.manager.current_state().unwrap().pods.right.is_in_ear);

    // ...and then the address-change heuristics.
    assert!(h.feed(&trace_adv(0xBBBB, -79, 0x2b, 0x68, 0x8f)).is_none());
    let accepted = h.feed(&trace_adv(0xBBBB, -70, 0x2b, 0x88, 0x8f)).expect("plausible stranger");
    assert!(accepted.new_state.pods.right.is_in_ear);
}

#[test]
fn remembers_side_address_across_state_reset() {
    let mut h =
        Harness::with_intervals(Intervals { lost: Duration::from_secs(10), state_reset: Duration::from_millis(50) });
    assert!(h.feed(&trace_adv(0xAAAA, -76, 0x2b, 0x88, 0x8f)).is_some());
    h.idle(Duration::from_millis(250));

    let weak = h.feed(&trace_adv(0xAAAA, -88, 0x21, 0x88, 0x8f)).expect("known address");
    assert!(weak.old_state.is_some());
    assert!(!weak.new_state.pods.left.is_in_ear && !weak.new_state.pods.right.is_in_ear);

    // Only the classic Bluetooth disconnect forgets the addresses.
    h.manager.disconnect();
    assert!(h.feed(&trace_adv(0xAAAA, -88, 0x2b, 0x88, 0x8f)).is_none());
}

#[test]
fn accepts_unknown_rssi_from_tracked_address() {
    let mut h = Harness::new();
    assert!(h.feed(&trace_adv(0xAAAA, -76, 0x2b, 0x88, 0x8f)).is_some());
    let unknown = h.feed(&trace_adv(0xAAAA, -127, 0x29, 0x88, 0x8f)).expect("tracked address");
    assert!(!unknown.new_state.pods.left.is_in_ear && unknown.new_state.pods.right.is_in_ear);
    assert!(h.feed(&trace_adv(0xBBBB, -127, 0x2b, 0x88, 0x8f)).is_none());
    let other = h.feed(&trace_adv(0xCCCC, -70, 0x0b, 0x88, 0x8f)).expect("other side");
    assert!(other.new_state.pods.right.is_in_ear);
    assert!(!other.new_state.pods.left.is_in_ear, "the left pod's own report still says it is out");
}

#[test]
fn a_pod_in_the_hand_does_not_overrule_the_worn_one() {
    // Only the left pod is worn. It reports itself in the ear (0x23); the right pod reports both
    // out (0x01). Each pod's own bit counts, so the reports alternating does not flip the state.
    let mut h = Harness::new();
    let mut tracker = EarDetectionTracker::default();
    tracker.set_mode(apd_core::trackers::EarDetectionMode::AnyPod);
    let mut changes = Vec::new();
    for _ in 0..5 {
        for (address, status) in [(0xAAAA, 0x23), (0xBBBB, 0x01)] {
            if let Some(update) = h.feed(&trace_adv(address, -60, status, 0x88, 0x8f)) {
                assert!(update.new_state.pods.left.is_in_ear && !update.new_state.pods.right.is_in_ear);
                changes.extend(tracker.update(&update.new_state));
            }
            h.idle(Duration::from_millis(300));
        }
    }
    assert!(changes.is_empty(), "{changes:?}");
}

#[test]
fn a_pod_that_went_silent_yields_to_the_newer_report() {
    let mut h = Harness::new();
    assert!(h.feed(&trace_adv(0xAAAA, -60, 0x23, 0x88, 0x8f)).is_some());
    h.idle(Duration::from_secs(4));
    let update = h.feed(&trace_adv(0xBBBB, -60, 0x01, 0x88, 0x8f)).expect("right pod");
    assert!(!update.new_state.pods.left.is_in_ear, "the left report is too old to count");
}

#[test]
fn merges_advertisements_from_both_sides() {
    let mut h = Harness::new();
    assert!(h.feed(&adv(0x1111, -45, Side::Left, 8, 6, 4, AIRPODS_PRO_2)).is_some());
    let update = h.feed(&adv(0x2222, -46, Side::Right, 9, 7, 5, AIRPODS_PRO_2)).expect("merge");
    assert!(update.old_state.is_some());
    assert_eq!(update.new_state.pods.left.battery.value(), Some(90));
    assert_eq!(update.new_state.pods.right.battery.value(), Some(70));
    assert_eq!(update.new_state.case_box.battery.value(), Some(50));
}

#[test]
fn rejects_conflicting_peer_battery_reports() {
    let mut h = Harness::new();
    let left = with_status(adv(0x1111, -72, Side::Left, 4, 15, 15, 0x201B), 0x22);
    let mut right = with_status(adv(0x2222, -55, Side::Right, 9, 9, 15, 0x201B), 0x0B);
    assert!(h.feed(&right).is_some());
    assert!(h.feed(&left).is_none());
    assert_eq!((h.battery(Side::Left), h.battery(Side::Right)), (Some(90), Some(90)));
    for _ in 0..5 {
        assert!(h.feed(&left).is_none());
        h.feed(&right);
        assert_eq!((h.battery(Side::Left), h.battery(Side::Right)), (Some(90), Some(90)));
    }
    // Genuine changes from the selected source must keep reaching the UI.
    right.apple_data[6] = 0x89;
    h.feed(&right);
    assert_eq!(h.battery(Side::Left), Some(80));
}

#[test]
fn replaces_weak_partial_report_with_stronger_complete_report() {
    let mut h = Harness::new();
    let partial = adv(0x1111, -72, Side::Left, 4, 15, 15, 0x201B);
    let complete = adv(0x2222, -55, Side::Right, 9, 9, 15, 0x201B);
    assert!(h.feed(&partial).is_some());
    let update = h.feed(&complete).expect("stronger complete report");
    assert_eq!(update.new_state.pods.left.battery.value(), Some(90));
    assert_eq!(update.new_state.pods.right.battery.value(), Some(90));
    assert!(h.feed(&partial).is_none());
    assert_eq!(h.battery(Side::Left), Some(90));
}

#[test]
fn keeps_stronger_partial_report_when_complete_report_is_weaker() {
    let mut h = Harness::new();
    h.feed(&adv(0x1111, -45, Side::Left, 4, 15, 15, 0x201B));
    assert!(h.feed(&adv(0x2222, -65, Side::Right, 9, 9, 15, 0x201B)).is_none());
    assert_eq!(h.battery(Side::Left), Some(40));
}

fn replay_capture(fixture: &str) {
    let text =
        std::fs::read_to_string(format!("{}/tests/fixtures/{fixture}", env!("CARGO_MANIFEST_DIR"))).expect("fixture");
    let mut h = Harness::new();
    let mut selected_complete_report = false;
    let mut packets = 0;
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let field = |name: &str| -> &str {
            line.split_whitespace()
                .find_map(|part| part.strip_prefix(&format!("{name}=")))
                .unwrap_or_else(|| panic!("{name} missing in {line}"))
        };
        let number = |name: &str| field(name).parse::<i64>().expect("number");
        let side = if field("side") == "L" { Side::Left } else { Side::Right };
        let raw = with_status(
            adv(
                0x1000 + number("source") as u64,
                number("rssi") as i16,
                side,
                number("left") as u8,
                number("right") as u8,
                number("case") as u8,
                0x201B,
            ),
            number("flags") as u8,
        );
        h.feed(&raw);
        let state = h.manager.current_state().expect("state");
        selected_complete_report |= state.pods.left.battery.value() == Some(90);
        if selected_complete_report {
            assert_eq!(state.pods.left.battery.value(), Some(90), "{line}");
            assert_eq!(state.pods.right.battery.value(), Some(90), "{line}");
        }
        packets += 1;
    }
    assert!(selected_complete_report);
    assert!(packets > 30);
}

#[test]
fn replays_conflicting_airpods_4_anc_capture_with_two_sources() {
    replay_capture("AirPods4AncConflictingBattery.txt");
}

#[test]
fn replays_conflicting_airpods_4_anc_capture_with_three_sources() {
    replay_capture("AirPods4AncThreeSources.txt");
}

#[test]
fn accepts_partial_report_from_selected_source() {
    let mut h = Harness::new();
    h.feed(&adv(0x2222, -50, Side::Right, 9, 9, 15, 0x201B));
    let update = h.feed(&adv(0x2222, -50, Side::Right, 15, 8, 15, 0x201B)).expect("same source");
    assert!(!update.new_state.pods.left.battery.available());
    assert_eq!(update.new_state.pods.right.battery.value(), Some(80));
}

#[test]
fn accepts_partial_replacement_after_selected_source_expires() {
    let mut h = Harness::new();
    h.feed(&adv(0x2222, -50, Side::Right, 9, 9, 15, 0x201B));
    let partial = adv(0x1111, -70, Side::Right, 15, 9, 15, 0x201B);
    assert!(h.feed(&partial).is_none());
    assert_eq!(h.battery(Side::Left), Some(90));

    // Rejected sources must not keep the selected advertisement alive indefinitely.
    h.idle(Duration::from_secs(11));
    let update = h.feed(&partial).expect("after expiry");
    assert!(!update.new_state.pods.left.battery.available());
    assert_eq!(update.new_state.pods.right.battery.value(), Some(90));
}

#[test]
fn recovers_from_weaker_startup_source() {
    for (same_side, complete_first) in [(true, false), (true, true), (false, false), (false, true)] {
        let mut h = Harness::new();
        let initial = adv(
            0x1111,
            -72,
            if same_side { Side::Right } else { Side::Left },
            if complete_first { 1 } else { 15 },
            2,
            3,
            0x201B,
        );
        let mut desired = adv(0x2222, -50, Side::Right, 9, 9, 5, 0x201B);
        desired.apple_data[7] |= 0x70;
        assert!(h.feed(&initial).is_some());
        let update = h.feed(&desired).expect("desired replaces initial");
        let state = &update.new_state;
        assert_eq!(state.pods.left.battery.value(), Some(90));
        assert_eq!(state.pods.right.battery.value(), Some(90));
        assert_eq!(state.case_box.battery.value(), Some(50));
        assert!(state.pods.left.is_charging && state.pods.right.is_charging && state.case_box.is_charging);
        for _ in 0..5 {
            assert!(h.feed(&initial).is_none());
            assert!(h.feed(&desired).is_none());
            let state = h.manager.current_state().unwrap();
            assert!(state.pods.left.is_charging && state.pods.right.is_charging && state.case_box.is_charging);
        }
    }
}

#[test]
fn accepts_adjacent_battery_steps_after_address_rotation() {
    let mut h = Harness::new();
    h.feed(&adv(0x1111, -50, Side::Right, 8, 7, 5, AIRPODS_PRO_2));
    let mut rotated = adv(0x2222, -51, Side::Right, 9, 8, 6, AIRPODS_PRO_2);
    rotated.apple_data[7] |= 0x70;
    let update = h.feed(&rotated).expect("rotation");
    let state = &update.new_state;
    assert_eq!(state.pods.left.battery.value(), Some(90));
    assert_eq!(state.pods.right.battery.value(), Some(80));
    assert_eq!(state.case_box.battery.value(), Some(60));
    assert!(state.pods.left.is_charging && state.pods.right.is_charging && state.case_box.is_charging);
}

#[test]
fn rejects_conflicting_same_side_source_without_stronger_signal() {
    let mut h = Harness::new();
    h.feed(&adv(0x1111, -50, Side::Right, 9, 9, 5, AIRPODS_PRO_2));
    assert!(h.feed(&adv(0x2222, -51, Side::Right, 1, 2, 3, AIRPODS_PRO_2)).is_none());
    assert_eq!((h.battery(Side::Left), h.battery(Side::Right)), (Some(90), Some(90)));
}

#[test]
fn unknown_rssi_never_counts_as_weaker_source() {
    for same_side in [true, false] {
        let mut h = Harness::new();
        let side = if same_side { Side::Right } else { Side::Left };
        h.feed(&adv(0x1111, -50, side, 9, 9, 5, AIRPODS_PRO_2));
        h.feed(&adv(0x1111, -127, side, 9, 9, 5, AIRPODS_PRO_2));
        assert!(h.feed(&adv(0x2222, -60, Side::Right, 1, 2, 3, AIRPODS_PRO_2)).is_none());
        assert_eq!((h.battery(Side::Left), h.battery(Side::Right)), (Some(90), Some(90)));
    }
}

#[test]
fn preserves_compatible_peer_case_report() {
    let mut h = Harness::new();
    let mut initial = adv(0x1111, -65, Side::Left, 9, 9, 5, AIRPODS_PRO_2);
    initial.apple_data[7] |= 0x70;
    h.feed(&initial);
    let update = h.feed(&adv(0x2222, -50, Side::Right, 9, 9, 15, AIRPODS_PRO_2)).expect("peer");
    let state = &update.new_state;
    assert_eq!(state.pods.left.battery.value(), Some(90));
    assert!(!state.pods.left.is_charging && !state.pods.right.is_charging);
    assert_eq!(state.case_box.battery.value(), Some(50));
    assert!(state.case_box.is_charging);

    initial.apple_data[7] = 6;
    assert!(h.feed(&initial).is_some());
    let state = h.manager.current_state().unwrap();
    assert_eq!(state.case_box.battery.value(), Some(60));
    assert!(!state.case_box.is_charging);
}

#[test]
fn rejects_advertisements_from_different_models() {
    let mut h = Harness::new();
    assert_eq!(h.feed(&default_adv(0x1111, -45, Side::Left)).unwrap().new_state.model, apd_core::Model::AirPodsPro2);
    assert!(h.feed(&adv(0x2222, -46, Side::Right, 8, 7, 5, 0x2013)).is_none());
    assert_eq!(h.manager.current_state().unwrap().model, apd_core::Model::AirPodsPro2);
}

#[test]
fn accepts_known_model_after_unknown_advertisement() {
    let mut h = Harness::new();
    let unknown = h.feed(&adv(0x1111, -45, Side::Left, 8, 7, 5, 0xffff)).expect("unknown model");
    assert_eq!(unknown.new_state.model, apd_core::Model::Unknown);
    let known = h.feed(&default_adv(0x2222, -46, Side::Right)).expect("known model");
    assert_eq!(known.new_state.model, apd_core::Model::AirPodsPro2);
}

#[test]
fn reports_lost_device_once_per_state() {
    let mut h = Harness::new();
    h.feed(&default_adv(0x1111, -45, Side::Left));
    let now = h.clock.advance(Duration::from_secs(10));
    assert!(h.manager.tick(now));
    assert!(h.manager.current_state().is_none());
    let now = h.clock.advance(Duration::from_secs(10));
    assert!(!h.manager.tick(now));
}

struct Step {
    address: u64,
    rssi: i16,
    status: u8,
    idle_before: Duration,
}

const fn step(address: u64, rssi: i16, status: u8) -> Step {
    Step { address, rssi, status, idle_before: Duration::ZERO }
}

const fn step_after(address: u64, rssi: i16, status: u8, idle_ms: u64) -> Step {
    Step { address, rssi, status, idle_before: Duration::from_millis(idle_ms) }
}

/// Feeds the steps like `Manager` does and returns the "both in ear" transitions.
fn replay(h: &mut Harness, tracker: &mut EarDetectionTracker, steps: &[Step]) -> Vec<bool> {
    let mut transitions = Vec::new();
    for step in steps {
        if !step.idle_before.is_zero() {
            h.idle(step.idle_before);
        }
        if let Some(update) = h.feed(&trace_adv(step.address, step.rssi, step.status, 0xaa, 0x8f)) {
            if let Some(changed) = tracker.update(&update.new_state) {
                transitions.push(changed);
            }
        }
    }
    transitions
}

#[test]
fn trace_replay_pauses_once_and_resumes_once() {
    let mut h =
        Harness::with_intervals(Intervals { lost: Duration::from_millis(100), state_reset: Duration::from_secs(10) });
    let mut tracker = EarDetectionTracker::default();
    let l = TRACE_LEFT_POD;
    let steps = [
        step(l, -82, 0x2b),
        step(l, -84, 0x2b),
        step(l, -76, 0x2b),
        step(l, -88, 0x2b),
        step(l, -82, 0x2b),
        step(l, -82, 0x2b),
        step(l, -88, 0x2b),
        step(l, -82, 0x2b),
        step(l, -82, 0x23),
        step(l, -88, 0x23),
        step(l, -88, 0x23),
        step_after(l, -80, 0x23, 300),
        step(l, -84, 0x23),
        step(l, -84, 0x23),
        step(l, -74, 0x23),
        step(l, -96, 0x23),
        step(l, -90, 0x23),
        step(l, -84, 0x23),
        step(l, -84, 0x23),
        step(l, -88, 0x23),
        step(l, -90, 0x29),
        step(l, -82, 0x29),
        step_after(l, -86, 0x29, 300),
        step(l, -88, 0x29),
        step(l, -92, 0x29),
        step(l, -86, 0x29),
        step(l, -88, 0x29),
        step(l, -78, 0x2b),
        step(l, -78, 0x2b),
        step(l, -76, 0x2b),
        step(l, -80, 0x2b),
        step(l, -74, 0x2b),
    ];
    assert_eq!(replay(&mut h, &mut tracker, &steps), vec![false, true]);
}

#[test]
fn trace_replay_follows_alternating_broadcaster() {
    let mut h =
        Harness::with_intervals(Intervals { lost: Duration::from_millis(500), state_reset: Duration::from_millis(50) });
    let mut tracker = EarDetectionTracker::default();
    let (l, r) = (TRACE_LEFT_POD, TRACE_RIGHT_POD);
    let until_right_pod_out = [
        step(l, -78, 0x2b),
        step(l, -82, 0x2b),
        step(l, -78, 0x29),
        step(l, -96, 0x29),
        step(r, -68, 0x03),
        step(r, -80, 0x03),
        step(r, -70, 0x0b),
        step(r, -70, 0x0b),
        step(r, -70, 0x0b),
        step(r, -74, 0x0b),
        step(r, -76, 0x0b),
        step_after(r, -82, 0x0b, 150),
        step(r, -72, 0x0b),
        step(r, -86, 0x0b),
        step(r, -78, 0x0b),
        step(r, -80, 0x09),
        step(r, -80, 0x09),
        step_after(l, -84, 0x23, 250),
        step_after(l, -86, 0x23, 250),
        step_after(l, -88, 0x23, 250),
    ];
    assert_eq!(replay(&mut h, &mut tracker, &until_right_pod_out), vec![false, true, false]);
    assert!(!h.manager.current_state().expect("state kept").pods.right.is_in_ear);

    let until_both_in = [
        step(l, -78, 0x23),
        step(l, -100, 0x23),
        step(l, -84, 0x23),
        step_after(l, -90, 0x23, 150),
        step(l, -92, 0x23),
        step(l, -92, 0x23),
        step(l, -84, 0x23),
        step(l, -82, 0x23),
        step(l, -78, 0x23),
        step(l, -80, 0x23),
        step(l, -78, 0x23),
        step(l, -76, 0x23),
        step(l, -88, 0x23),
        step(l, -80, 0x23),
        step(l, -80, 0x2b),
    ];
    assert_eq!(replay(&mut h, &mut tracker, &until_both_in), vec![true]);
}
