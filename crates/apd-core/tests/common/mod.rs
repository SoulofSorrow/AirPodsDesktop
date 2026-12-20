// Shared by the integration tests; not every test file uses every helper.
#![allow(dead_code)]

use apd_core::{RawAdvertisement, Side};

pub const AIRPODS_PRO_2: u16 = 0x2014;

/// Builds a proximity pairing packet. Batteries are in tenths (0 to 10, 15 = unavailable).
pub fn make_packet(
    model_id: u16,
    side: Side,
    left_battery: u8,
    right_battery: u8,
    case_battery: u8,
    both_in_case: bool,
    lid_opened: bool,
) -> Vec<u8> {
    let mut packet = vec![0u8; 27];
    packet[0] = 0x07;
    packet[1] = 25;
    packet[3..5].copy_from_slice(&model_id.to_le_bytes());

    const CURRENT_IN_EAR: u8 = 1 << 1;
    const BOTH_IN_CASE: u8 = 1 << 2;
    const ANOTHER_IN_EAR: u8 = 1 << 3;
    const BROADCAST_FROM_LEFT: u8 = 1 << 5;
    packet[5] = CURRENT_IN_EAR | ANOTHER_IN_EAR;
    if both_in_case {
        packet[5] |= BOTH_IN_CASE;
    }
    if side == Side::Left {
        packet[5] |= BROADCAST_FROM_LEFT;
        packet[6] = (right_battery << 4) | left_battery;
    } else {
        packet[6] = (left_battery << 4) | right_battery;
    }
    packet[7] = case_battery;
    packet[8] = if lid_opened { 0 } else { 1 << 3 };
    packet
}

pub fn adv(
    address: u64,
    rssi: i16,
    side: Side,
    left: u8,
    right: u8,
    case_battery: u8,
    model_id: u16,
) -> RawAdvertisement {
    RawAdvertisement { address, rssi, apple_data: make_packet(model_id, side, left, right, case_battery, true, true) }
}

/// Defaults of the C++ tests: AirPods Pro 2, 80 / 70 / 50 %.
pub fn default_adv(address: u64, rssi: i16, side: Side) -> RawAdvertisement {
    adv(address, rssi, side, 8, 7, 5, AIRPODS_PRO_2)
}

/// The ProximityPairing payload captured from AirPods Pro 2 (USB-C, 0x2024) in the trace behind
/// upstream issue #86. `status` carries the in-ear and broadcast-side bits.
pub fn trace_adv(address: u64, rssi: i16, status: u8, battery: u8, charging: u8) -> RawAdvertisement {
    let mut packet = vec![0x07, 0x19, 0x01, 0x24, 0x20, status, battery, charging, 0x11, 0x00, 0x05];
    packet.resize(27, 0);
    RawAdvertisement { address, rssi, apple_data: packet }
}

pub const TRACE_LEFT_POD: u64 = 11_520_552_839_697_973_932;
pub const TRACE_RIGHT_POD: u64 = 16_108_278_626_836_700_337;
