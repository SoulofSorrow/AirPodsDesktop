mod common;

use std::time::{Duration, Instant};

use apd_core::trackers::{EarDetectionMode, EarDetectionTracker, Lid, LidTracker, ResumeWindow};
use apd_core::{DeviceTracker, Intervals, Side, State, TrackerEvent};
use common::*;

fn secs(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

#[test]
fn tracks_lid_across_short_gaps() {
    let start = Instant::now();
    let mut tracker = LidTracker::default();

    assert_eq!(tracker.update(None, Lid::Opened, start), Some(true));
    assert_eq!(tracker.update(Some(Lid::Opened), Lid::Opened, start + secs(1)), None);

    // The device is lost while the lid stays open and comes back later (upstream #233).
    tracker.on_lost(start + secs(40));
    assert_eq!(tracker.update(None, Lid::Opened, start + secs(70)), None);

    assert_eq!(tracker.update(Some(Lid::Opened), Lid::Closed, start + secs(80)), Some(false));
    tracker.on_lost(start + secs(90));
    assert_eq!(tracker.update(None, Lid::Opened, start + secs(95)), Some(true));

    // After a long gap the last lid state is no longer trusted.
    tracker.on_lost(start + secs(100));
    assert_eq!(tracker.update(None, Lid::Opened, start + secs(101) + LidTracker::MEMORY), Some(true));

    // Binding another device forgets the last lid state.
    tracker.on_lost(start + secs(200));
    tracker.reset();
    assert_eq!(tracker.update(None, Lid::Opened, start + secs(201)), Some(true));
}

#[test]
fn tracks_lid_while_pods_are_out() {
    let start = Instant::now();
    let mut tracker = LidTracker::default();
    assert_eq!(tracker.update(None, Lid::Opened, start), Some(true));
    assert_eq!(tracker.update(Some(Lid::Opened), Lid::Unobservable, start + secs(1)), None);
    assert_eq!(tracker.update(Some(Lid::Unobservable), Lid::Unobservable, start + secs(2)), None);
    assert_eq!(tracker.update(Some(Lid::Unobservable), Lid::Closed, start + secs(3)), Some(false));
    assert_eq!(tracker.update(Some(Lid::Closed), Lid::Unobservable, start + secs(4)), None);
    assert_eq!(tracker.update(Some(Lid::Unobservable), Lid::Opened, start + secs(5)), Some(true));
    tracker.reset();
    assert_eq!(tracker.update(None, Lid::Closed, start + secs(6)), None);
}

#[test]
fn ear_detection_tracker_survives_state_loss() {
    let state = |left: bool, right: bool| {
        let mut state = State::default();
        state.pods.left.is_in_ear = left;
        state.pods.right.is_in_ear = right;
        state
    };
    let mut tracker = EarDetectionTracker::default();
    assert_eq!(tracker.update(&state(true, true)), None);
    assert_eq!(tracker.update(&state(true, false)), Some(false));
    assert_eq!(tracker.update(&state(false, false)), None);
    assert_eq!(tracker.update(&state(true, true)), Some(true));
    tracker.reset();
    assert_eq!(tracker.update(&state(true, true)), None);
}

fn worn(left: bool, right: bool) -> State {
    let mut state = State::default();
    state.pods.left.is_in_ear = left;
    state.pods.right.is_in_ear = right;
    state
}

#[test]
fn any_pod_mode_works_with_a_single_pod() {
    let mut both = EarDetectionTracker::default();
    let mut any = EarDetectionTracker::default();
    any.set_mode(EarDetectionMode::AnyPod);
    for tracker in [&mut both, &mut any] {
        assert_eq!(tracker.update(&worn(false, false)), None);
    }
    // One pod in: only the one-pod mode notices.
    assert_eq!(both.update(&worn(true, false)), None);
    assert_eq!(any.update(&worn(true, false)), Some(true));
    // Second pod in, then one out: only the two-pod mode notices.
    assert_eq!(both.update(&worn(true, true)), Some(true));
    assert_eq!(any.update(&worn(true, true)), None);
    assert_eq!(both.update(&worn(false, true)), Some(false));
    assert_eq!(any.update(&worn(false, true)), None);
    // Last pod out.
    assert_eq!(any.update(&worn(false, false)), Some(false));
}

#[test]
fn switching_the_mode_does_not_report_a_change() {
    let mut tracker = EarDetectionTracker::default();
    assert_eq!(tracker.update(&worn(true, false)), None);
    tracker.set_mode(EarDetectionMode::AnyPod);
    assert_eq!(tracker.update(&worn(true, false)), None);
    tracker.set_mode(EarDetectionMode::AnyPod);
    assert_eq!(tracker.update(&worn(false, false)), Some(false));
}

#[test]
fn resume_window_respects_the_limit() {
    let start = Instant::now();
    let mut window = ResumeWindow::default();
    assert!(!window.resume(None, start), "nothing was paused");
    assert!(!window.is_pending());
    window.paused(start);
    assert!(window.is_pending());
    assert!(window.resume(None, start + secs(36_000)));
    assert!(!window.is_pending(), "resuming ends the pause");
    assert!(!window.resume(None, start), "the pause ended");
    window.paused(start);
    assert!(window.resume(Some(secs(300)), start + secs(300)));
    window.paused(start);
    assert!(!window.resume(Some(secs(300)), start + secs(301)));
}

fn connected_tracker(now: Instant) -> DeviceTracker {
    let mut tracker = DeviceTracker::new(Intervals::default(), now);
    tracker.set_rssi_min(-80);
    tracker.bind(AIRPODS_PRO_2, "Julian's AirPods Pro - Find My");
    tracker.set_connected(true);
    tracker
}

#[test]
fn device_tracker_reports_state_lid_and_ears() {
    let now = Instant::now();
    let mut tracker = connected_tracker(now);

    let events = tracker.on_advertisement(&default_adv(1, -50, Side::Left), now);
    let TrackerEvent::StateUpdated(state) = &events[0] else { panic!("{events:?}") };
    assert_eq!(state.display_name, "Julian's AirPods Pro");
    assert!(events.contains(&TrackerEvent::LidToggled(true)));

    // Right pod out: not both in the ears any more.
    let mut raw = default_adv(1, -50, Side::Left);
    raw.apple_data[5] &= !(1 << 3);
    let events = tracker.on_advertisement(&raw, now + secs(1));
    assert!(events.contains(&TrackerEvent::Wearing(false)), "{events:?}");
}

#[test]
fn device_tracker_ignores_other_models_and_disconnected_devices() {
    let now = Instant::now();
    let mut tracker = connected_tracker(now);
    assert!(tracker.on_advertisement(&adv(1, -50, Side::Left, 8, 7, 5, 0x2013), now).is_empty());

    tracker.set_connected(false);
    assert!(tracker.on_advertisement(&default_adv(1, -50, Side::Left), now).is_empty());
    assert!(!tracker
        .on_advertisement(&RawAdvertisement { address: 1, rssi: -50, apple_data: vec![1, 2] }, now)
        .iter()
        .any(|_| true));
}

#[test]
fn device_tracker_reports_lost_device_and_disconnect() {
    let now = Instant::now();
    let mut tracker = connected_tracker(now);
    tracker.on_advertisement(&default_adv(1, -50, Side::Left), now);
    assert_eq!(tracker.tick(now + secs(10)), vec![TrackerEvent::Disconnected]);

    tracker.on_advertisement(&default_adv(1, -50, Side::Left), now + secs(11));
    assert_eq!(tracker.set_connected(false), vec![TrackerEvent::Disconnected]);
    assert!(tracker.current_state().is_none());
}

use apd_core::RawAdvertisement;
