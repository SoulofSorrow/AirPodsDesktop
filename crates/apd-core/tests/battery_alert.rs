use apd_core::battery_alert::{LowBatteryAlert, Part, Warning};
use apd_core::presentation::{BatteryBadge, BatteryPresentation, Presentation, Status};

fn battery(value: u8, charging: bool) -> BatteryPresentation {
    BatteryPresentation { visible: true, charging, value, badge: BatteryBadge::None }
}

fn presentation(left: u8, right: u8, case: u8, charging: bool) -> Presentation {
    Presentation {
        status: Status::Connected,
        left_battery: battery(left, false),
        right_battery: battery(right, false),
        case_battery: battery(case, charging),
        ..Presentation::default()
    }
}

#[test]
fn warns_once_per_discharge() {
    let mut alert = LowBatteryAlert::default();
    assert!(alert.update(&presentation(50, 50, 50, false)).is_empty());
    assert_eq!(alert.update(&presentation(20, 50, 50, false)), vec![Warning { part: Part::Left, level: 20 }]);
    assert!(alert.update(&presentation(15, 50, 50, false)).is_empty());
    assert!(alert.update(&presentation(24, 50, 50, false)).is_empty(), "small rises do not re-arm");
    assert!(alert.update(&presentation(20, 50, 50, false)).is_empty());
    assert!(alert.update(&presentation(30, 50, 50, false)).is_empty());
    assert_eq!(alert.update(&presentation(19, 50, 50, false)), vec![Warning { part: Part::Left, level: 19 }]);
}

#[test]
fn charging_parts_do_not_warn_and_re_arm() {
    let mut alert = LowBatteryAlert::default();
    assert!(alert.update(&presentation(50, 50, 10, true)).is_empty());
    assert_eq!(alert.update(&presentation(50, 50, 10, false)), vec![Warning { part: Part::Case, level: 10 }]);
    assert!(alert.update(&presentation(50, 50, 10, true)).is_empty());
    assert_eq!(alert.update(&presentation(50, 50, 10, false)), vec![Warning { part: Part::Case, level: 10 }]);
}

#[test]
fn reports_several_parts_and_ignores_hidden_or_disconnected() {
    let mut alert = LowBatteryAlert::default();
    let mut both_low = presentation(10, 12, 50, false);
    both_low.status = Status::Disconnected;
    assert!(alert.update(&both_low).is_empty());
    both_low.status = Status::Connected;
    both_low.case_battery.visible = false;
    assert_eq!(
        alert.update(&both_low),
        vec![Warning { part: Part::Left, level: 10 }, Warning { part: Part::Right, level: 12 }]
    );
}
