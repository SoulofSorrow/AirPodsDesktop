use std::time::{Duration, SystemTime, UNIX_EPOCH};

use apd_core::battery_history::BatteryHistory;
use apd_core::presentation::{BatteryBadge, BatteryPresentation, Presentation, Status};

fn battery(value: u8, charging: bool) -> BatteryPresentation {
    BatteryPresentation { visible: true, charging, value, badge: BatteryBadge::None }
}

fn connected(left: u8, right: u8, charging: bool) -> Presentation {
    Presentation {
        status: Status::Connected,
        left_battery: battery(left, charging),
        right_battery: battery(right, charging),
        case_battery: battery(80, false),
        ..Presentation::default()
    }
}

fn at(minutes: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_800_000_000 + minutes * 60)
}

#[test]
fn keeps_one_sample_a_minute_while_connected() {
    let mut history = BatteryHistory::default();
    history.record(&connected(90, 90, false), at(0));
    history.record(&connected(80, 90, false), at(0) + Duration::from_secs(30));
    history.record(&Presentation::default(), at(1));
    history.record(&connected(70, 90, false), at(2));
    let samples = history.history().samples;
    assert_eq!(samples.len(), 2);
    assert_eq!(samples[0].left, Some(80), "the newest values of the minute");
    assert_eq!(samples[1].left, Some(70));
}

#[test]
fn estimates_from_the_emptier_pod() {
    let mut history = BatteryHistory::default();
    // Right pod drops 1% every 2 minutes for an hour: 90 -> 60.
    for minute in 0..=60 {
        history.record(&connected(95, 90 - u8::try_from(minute / 2).unwrap(), false), at(minute));
    }
    // 60% left at 0.5% a minute.
    assert_eq!(history.history().minutes_left, Some(120));
}

#[test]
fn no_estimate_while_charging_or_without_a_drop() {
    let mut history = BatteryHistory::default();
    for minute in 0..30 {
        history.record(&connected(80, 80, false), at(minute));
    }
    assert_eq!(history.history().minutes_left, None, "no drop");
    history.record(&connected(70, 70, true), at(31));
    assert_eq!(history.history().minutes_left, None, "charging");
}

#[test]
fn history_is_bounded() {
    let mut history = BatteryHistory::default();
    for minute in 0..2000 {
        history.record(&connected(50, 50, false), at(minute));
    }
    assert_eq!(history.history().samples.len(), 24 * 60);
}
