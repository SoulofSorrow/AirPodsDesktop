use std::time::{Duration, Instant};

use apd_core::quick_connect::{
    normalize_id, Action, AudioDevice, Outcome, PlaybackDebouncer, QuickConnect, RequestResult,
};

const TIMEOUT: Duration = Duration::from_secs(10);
const COOLDOWN: Duration = Duration::from_secs(30);

fn controller() -> QuickConnect {
    let mut controller = QuickConnect::new(TIMEOUT, COOLDOWN);
    controller.set_devices(vec![AudioDevice { id: "{A}".into(), name: "AirPods".into(), connected: false }]);
    controller
}

fn notify(outcome: Outcome, name: &str) -> Action {
    Action::Notify { outcome, device_name: name.into() }
}

fn start() -> Action {
    Action::Start { device_id: "{A}".into() }
}

fn finished(outcome: Outcome) -> RequestResult {
    RequestResult { device_name: "AirPods".into(), outcome }
}

#[test]
fn normalizes_container_ids() {
    assert_eq!(normalize_id(" {ABC-def} "), "abc-def");
    assert_eq!(normalize_id("abc"), "abc");
}

#[test]
fn disabled_click_does_nothing_but_tell() {
    let now = Instant::now();
    let mut controller = controller();
    controller.set_device_id("{A}");
    assert_eq!(controller.request(now), vec![notify(Outcome::Disabled, "")]);
    assert!(!controller.is_busy());
}

#[test]
fn missing_device_is_reported() {
    let now = Instant::now();
    let mut controller = controller();
    controller.set_enabled(true);
    assert_eq!(controller.request(now), vec![notify(Outcome::NoDevice, "")]);
}

#[test]
fn backend_results_are_reported() {
    for outcome in [Outcome::DeviceUnavailable, Outcome::AlreadyConnected, Outcome::Failed] {
        let now = Instant::now();
        let mut controller = controller();
        controller.set_enabled(true);
        controller.set_device_id("{A}");
        assert_eq!(controller.request(now), vec![start()]);
        assert!(controller.is_busy());
        assert_eq!(controller.on_request_finished(finished(outcome), now), vec![notify(outcome, "AirPods")]);
        assert!(!controller.is_busy());
    }
}

#[test]
fn repeated_clicks_report_progress_and_start_once() {
    let now = Instant::now();
    let mut controller = controller();
    controller.set_enabled(true);
    controller.set_device_id("{A}");
    assert_eq!(controller.request(now), vec![start()]);
    assert_eq!(controller.request(now), vec![notify(Outcome::RequestStarted, "AirPods")]);
    controller.on_request_finished(finished(Outcome::RequestStarted), now);
    assert_eq!(controller.request(now), vec![notify(Outcome::RequestStarted, "AirPods")]);
}

#[test]
fn pending_request_keeps_its_device() {
    let now = Instant::now();
    let mut controller = controller();
    controller.set_enabled(true);
    controller.set_device_id("{A}");
    controller.request(now);
    controller.on_request_finished(finished(Outcome::RequestStarted), now);
    controller.set_device_id("{B}");
    assert!(controller.on_endpoint_state("{B}", true, now).is_empty());
    assert_eq!(
        controller.on_endpoint_state("{a}", true, now),
        vec![Action::StopObserving, notify(Outcome::Connected, "AirPods")]
    );
    assert!(!controller.is_busy());
}

#[test]
fn endpoint_up_during_the_request_completes_it() {
    let now = Instant::now();
    let mut controller = controller();
    controller.set_enabled(true);
    controller.set_device_id("{A}");
    controller.request(now);
    assert!(controller.on_endpoint_state("{A}", true, now).is_empty());
    assert_eq!(
        controller.on_request_finished(finished(Outcome::RequestStarted), now),
        vec![Action::StopObserving, notify(Outcome::Connected, "AirPods")]
    );
    assert!(!controller.is_busy());
}

#[test]
fn request_times_out() {
    let now = Instant::now();
    let mut controller = controller();
    controller.set_enabled(true);
    controller.set_device_id("{A}");
    controller.request(now);
    controller.on_request_finished(finished(Outcome::RequestStarted), now);
    assert_eq!(controller.deadline(), Some(now + TIMEOUT));
    assert!(controller.tick(now + TIMEOUT - Duration::from_millis(1)).is_empty());
    assert_eq!(controller.tick(now + TIMEOUT), vec![Action::StopObserving, notify(Outcome::TimedOut, "AirPods")]);
    assert_eq!(controller.deadline(), None);
}

#[test]
fn playback_connects_without_the_tray_option_and_only_once() {
    let now = Instant::now();
    let mut controller = controller();
    controller.set_device_id("{A}");
    controller.set_auto_connect(true);
    assert_eq!(controller.on_playback(true, now), vec![start()]);
    assert!(controller.on_playback(true, now).is_empty());
    assert!(controller.on_playback(false, now).is_empty());
    assert!(controller.on_playback(true, now).is_empty());
    controller.on_request_finished(finished(Outcome::RequestStarted), now);
    assert_eq!(
        controller.on_endpoint_state("{A}", true, now),
        vec![Action::StopObserving, notify(Outcome::Connected, "AirPods")]
    );
    // Playback goes on: no new request.
    assert!(controller.on_playback(true, now).is_empty());
}

#[test]
fn automatic_check_of_a_connected_device_is_silent() {
    let now = Instant::now();
    let mut controller = controller();
    controller.set_device_id("{A}");
    controller.set_auto_connect(true);
    controller.on_playback(true, now);
    assert!(controller.on_request_finished(finished(Outcome::AlreadyConnected), now).is_empty());
    controller.set_enabled(true);
    controller.request(now);
    assert_eq!(
        controller.on_request_finished(finished(Outcome::AlreadyConnected), now),
        vec![notify(Outcome::AlreadyConnected, "AirPods")]
    );
}

#[test]
fn click_joins_an_automatic_check() {
    let now = Instant::now();
    let mut controller = controller();
    controller.set_enabled(true);
    controller.set_device_id("{A}");
    controller.set_auto_connect(true);
    controller.on_playback(true, now);
    assert_eq!(controller.request(now), vec![notify(Outcome::RequestStarted, "AirPods")]);
    assert_eq!(
        controller.on_request_finished(finished(Outcome::AlreadyConnected), now),
        vec![notify(Outcome::AlreadyConnected, "AirPods")]
    );
}

#[test]
fn automatic_connect_needs_a_device_and_the_option() {
    let now = Instant::now();
    let mut controller = controller();
    controller.set_enabled(true);
    controller.set_device_id("{A}");
    assert!(controller.on_playback(true, now).is_empty());
    controller.set_device_id("");
    controller.set_auto_connect(true);
    controller.on_playback(false, now);
    assert!(controller.on_playback(true, now).is_empty());
}

#[test]
fn failed_automatic_attempt_waits_for_the_cooldown_and_new_playback() {
    let now = Instant::now();
    let mut controller = controller();
    controller.set_device_id("{A}");
    controller.set_auto_connect(true);
    assert_eq!(controller.on_playback(true, now), vec![start()]);
    assert_eq!(
        controller.on_request_finished(finished(Outcome::Failed), now),
        vec![notify(Outcome::Failed, "AirPods")]
    );

    controller.on_playback(false, now);
    assert!(controller.on_playback(true, now).is_empty(), "within the cooldown");
    let later = now + COOLDOWN;
    assert!(controller.on_playback(true, later).is_empty(), "playback did not start again");
    controller.on_playback(false, later);
    assert_eq!(controller.on_playback(true, later), vec![start()]);
    controller.on_request_finished(finished(Outcome::Failed), later);

    controller.set_auto_connect(false);
    let much_later = later + COOLDOWN;
    controller.on_playback(false, much_later);
    assert!(controller.on_playback(true, much_later).is_empty());
}

#[test]
fn stray_results_and_endpoints_are_ignored() {
    let now = Instant::now();
    let mut controller = controller();
    assert!(controller.on_request_finished(finished(Outcome::Failed), now).is_empty());
    assert!(controller.on_endpoint_state("{A}", true, now).is_empty());
    assert!(controller.tick(now).is_empty());
}

#[test]
fn debouncer_bridges_short_silence_and_ignores_unreadable_samples() {
    let start = Instant::now();
    let at = |ms: u64| start + Duration::from_millis(ms);
    let mut debouncer = PlaybackDebouncer::new(Duration::from_millis(1500));
    assert_eq!(debouncer.sample(Some(false), at(0)), None);
    assert_eq!(debouncer.sample(Some(true), at(100)), Some(true));
    assert_eq!(debouncer.sample(Some(false), at(500)), None);
    assert_eq!(debouncer.sample(Some(true), at(900)), None);
    assert_eq!(debouncer.sample(None, at(5000)), None);
    assert_eq!(debouncer.sample(Some(false), at(2300)), None);
    assert_eq!(debouncer.sample(Some(false), at(2400)), Some(false));
    assert_eq!(debouncer.sample(Some(true), at(2500)), Some(true));
}

#[test]
fn shortcut_connects_without_the_tray_option() {
    let now = Instant::now();
    let mut controller = controller();
    controller.set_device_id("{A}");
    assert_eq!(controller.request(now), vec![notify(Outcome::Disabled, "")]);
    assert_eq!(controller.request_by_shortcut(now), vec![start()]);
    assert!(!controller.is_enabled(), "the tray option stays off");
}
