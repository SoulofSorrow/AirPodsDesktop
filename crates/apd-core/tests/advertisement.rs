mod common;

use apd_core::advertisement::resolve_display_name;
use apd_core::protocol::ProximityPacket;
use apd_core::{Advertisement, Model, RawAdvertisement, Side};
use common::*;

fn parse(raw: &RawAdvertisement) -> Advertisement {
    Advertisement::parse(raw).expect("valid packet")
}

#[test]
fn rejects_malformed_packets() {
    assert!(ProximityPacket::parse(&[]).is_none());

    let mut packet = make_packet(AIRPODS_PRO_2, Side::Left, 8, 7, 5, true, true);
    assert!(ProximityPacket::parse(&packet).is_some());

    packet[0] = 0x05; // AirDrop
    assert!(ProximityPacket::parse(&packet).is_none());

    let mut packet = make_packet(AIRPODS_PRO_2, Side::Left, 8, 7, 5, true, true);
    packet[1] = 24;
    assert!(ProximityPacket::parse(&packet).is_none());
    packet[1] = 25;
    packet.push(0);
    assert!(ProximityPacket::parse(&packet).is_none());
}

#[test]
fn recognizes_airpods_5() {
    assert_eq!(Model::from_id(0x2030), Model::AirPods5);
    assert_eq!(Model::from_id(0x2036), Model::AirPods5);
    assert_eq!(Model::AirPods5.name(), "AirPods 5");

    for model_id in [0x2030, 0x2036] {
        let adv = parse(&adv(0x1234, -45, Side::Left, 8, 7, 5, model_id));
        assert_eq!(adv.state().model, Model::AirPods5);
        assert_eq!(adv.state().pods.left.battery.value(), Some(80));
        assert_eq!(adv.state().pods.right.battery.value(), Some(70));
        assert_eq!(adv.state().case_box.battery.value(), Some(50));
    }
}

#[test]
fn parses_captured_airpods_5_packets() {
    // Sanitized captures from AirPods 5 with Wireless Charging Case.
    for (side, status) in [(Side::Left, 0x35), (Side::Right, 0x55)] {
        let mut packet = vec![0x07, 0x19, 0x01, 0x30, 0x20, status, 0xaa, 0xba, 0x32, 0x00, 0x05];
        packet.resize(27, 0);
        let adv = parse(&RawAdvertisement { address: 1, rssi: -60, apple_data: packet });
        let state = adv.state();
        assert_eq!(state.model, Model::AirPods5);
        assert_eq!(adv.side(), side);
        assert_eq!(state.pods.left.battery.value(), Some(100));
        assert_eq!(state.pods.right.battery.value(), Some(100));
        assert_eq!(state.case_box.battery.value(), Some(100));
        assert!(state.pods.left.is_charging && state.pods.right.is_charging);
        assert!(!state.case_box.is_charging);
        assert!(!state.pods.left.is_in_ear && !state.pods.right.is_in_ear);
        assert!(state.case_box.is_both_pods_in_case);
        assert!(state.case_box.is_lid_opened);
    }
}

#[test]
fn resolves_display_names() {
    assert_eq!(resolve_display_name("AirPods", Model::AirPods5), "AirPods 5");
    assert_eq!(resolve_display_name("Kashionz's AirPods - Find My", Model::AirPods5), "Kashionz's AirPods");
    assert_eq!(resolve_display_name("", Model::AirPods5), "AirPods 5");
    assert_eq!(resolve_display_name("AirPods Max", Model::AirPodsMaxUsbC), "AirPods Max (USB-C)");
    assert_eq!(resolve_display_name("Studio AirPods Max - Find My", Model::AirPodsMaxUsbC), "Studio AirPods Max");
    assert_eq!(resolve_display_name("AirPods Max", Model::AirPodsMax), "AirPods Max");
}

#[test]
fn recognizes_airpods_max_usb_c() {
    assert_eq!(Model::from_id(0x201F), Model::AirPodsMaxUsbC);
    assert_eq!(Model::from_id(0x202D), Model::AirPodsMaxUsbC);
}

#[test]
fn parses_advertisement_state() {
    let adv = parse(&default_adv(0x1234, -45, Side::Left));
    let state = adv.state();
    assert_eq!(state.model, Model::AirPodsPro2);
    assert_eq!(adv.side(), Side::Left);
    assert_eq!(state.pods.left.battery.value(), Some(80));
    assert_eq!(state.pods.right.battery.value(), Some(70));
    assert_eq!(state.case_box.battery.value(), Some(50));
    assert!(state.pods.left.is_in_ear && state.pods.right.is_in_ear);
    assert!(state.case_box.is_both_pods_in_case && state.case_box.is_lid_opened);
}

#[test]
fn parses_in_ear_bits_per_broadcast_side() {
    let parse_status = |status: u8, charging: u8| parse(&trace_adv(0x1234, -45, status, 0x88, charging));

    let adv = parse_status(0x2b, 0x8f);
    assert_eq!(adv.state().model, Model::AirPodsPro2UsbC);
    assert_eq!(adv.side(), Side::Left);
    assert!(adv.state().pods.left.is_in_ear && adv.state().pods.right.is_in_ear);

    let state = parse_status(0x23, 0x8f).state().clone();
    assert!(state.pods.left.is_in_ear && !state.pods.right.is_in_ear);
    let state = parse_status(0x29, 0x8f).state().clone();
    assert!(!state.pods.left.is_in_ear && state.pods.right.is_in_ear);

    let adv = parse_status(0x0b, 0x8f);
    assert_eq!(adv.side(), Side::Right);
    assert!(adv.state().pods.left.is_in_ear && adv.state().pods.right.is_in_ear);
    let state = parse_status(0x03, 0x8f).state().clone();
    assert!(!state.pods.left.is_in_ear && state.pods.right.is_in_ear);
    let state = parse_status(0x09, 0x8f).state().clone();
    assert!(state.pods.left.is_in_ear && !state.pods.right.is_in_ear);

    // A charging pod reports a stale in-ear bit, so charging masks it.
    let state = parse_status(0x2b, 0x9f).state().clone();
    assert!(state.pods.left.is_charging && !state.pods.left.is_in_ear);
    assert!(state.pods.right.is_in_ear);
}

#[test]
fn collapses_single_battery_models() {
    // AirPods Max reports its battery in the field of the sending side only.
    let adv = parse(&adv(1, -50, Side::Right, 15, 6, 15, 0x200A));
    let state = adv.state();
    assert_eq!(state.pods.left.battery.value(), Some(60));
    assert_eq!(state.pods.right.battery.value(), Some(60));
    assert!(!state.case_box.battery.available());
}

#[test]
fn ignores_case_and_ear_bits_of_w1_beats() {
    let adv = parse(&adv(1, -50, Side::Left, 8, 8, 5, 0x2005));
    let state = adv.state();
    assert_eq!(state.model, Model::BeatsX);
    assert!(!state.case_box.is_both_pods_in_case && !state.case_box.is_lid_opened);
    assert!(!state.pods.left.is_in_ear && !state.pods.right.is_in_ear);
    assert!(!state.pods.left.is_in_case);
}

#[test]
fn desensitizes_trailing_payload() {
    let mut raw = default_adv(1, -50, Side::Left);
    raw.apple_data[20] = 0xab;
    let hex = parse(&raw).desensitized_hex();
    assert!(!hex.contains("ab"));
    assert_eq!(hex.split(' ').count(), 27);
}
