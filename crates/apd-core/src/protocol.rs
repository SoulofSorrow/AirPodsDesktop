//! The Apple Continuity "proximity pairing" packet that AirPods and Beats advertise.
//!
//! The packet has no left and right fields, only "current" (the earbud that sent it) and
//! "another". A flag says which earbud is the current one, so every accessor maps the fields to a
//! side.
//!
//! One pair of AirPods may appear as one or two advertising devices: the case has no radio, and
//! depending on the lid and in-ear state either one earbud or both advertise.

use crate::model::{Model, Side};

/// Apple's Bluetooth company identifier.
pub const APPLE_COMPANY_ID: u16 = 76;
/// Size of the manufacturer data of a proximity pairing packet.
pub const PACKET_LEN: usize = 27;

const PACKET_TYPE_PROXIMITY_PAIRING: u8 = 0x07;
const REMAINING_LENGTH: u8 = (PACKET_LEN - 2) as u8;
/// Battery nibbles above this mean "unavailable".
const MAX_BATTERY_NIBBLE: u8 = 10;
/// Bytes 11 to 26 may be a hash or encrypted payload that identifies the device.
const SENSITIVE_RANGE: std::ops::Range<usize> = 11..PACKET_LEN;

/// A validated proximity pairing packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProximityPacket {
    bytes: [u8; PACKET_LEN],
}

impl ProximityPacket {
    /// Accepts only complete proximity pairing packets.
    #[must_use]
    pub fn parse(data: &[u8]) -> Option<Self> {
        let bytes: [u8; PACKET_LEN] = data.try_into().ok()?;
        if bytes[0] != PACKET_TYPE_PROXIMITY_PAIRING || bytes[1] != REMAINING_LENGTH {
            return None;
        }
        Some(Self { bytes })
    }

    fn bit(byte: u8, bit: u8) -> bool {
        (byte >> bit) & 1 != 0
    }

    #[must_use]
    pub fn model_id(&self) -> u16 {
        u16::from_le_bytes([self.bytes[3], self.bytes[4]])
    }

    #[must_use]
    pub fn model(&self) -> Model {
        Model::from_id(self.model_id())
    }

    fn status(&self) -> u8 {
        self.bytes[5]
    }

    #[must_use]
    pub fn broadcast_side(&self) -> Side {
        if Self::bit(self.status(), 5) {
            Side::Left
        } else {
            Side::Right
        }
    }

    fn is_current(&self, side: Side) -> bool {
        self.broadcast_side() == side
    }

    fn battery_nibble(value: u8) -> Option<u8> {
        (value <= MAX_BATTERY_NIBBLE).then_some(value)
    }

    /// Battery in tenths (0 to 10), or `None` when unavailable.
    #[must_use]
    pub fn pod_battery(&self, side: Side) -> Option<u8> {
        let byte = self.bytes[6];
        let nibble = if self.is_current(side) { byte & 0x0F } else { byte >> 4 };
        Self::battery_nibble(nibble)
    }

    #[must_use]
    pub fn case_battery(&self) -> Option<u8> {
        Self::battery_nibble(self.bytes[7] & 0x0F)
    }

    #[must_use]
    pub fn is_pod_charging(&self, side: Side) -> bool {
        let bit = if self.is_current(side) { 4 } else { 5 };
        Self::bit(self.bytes[7], bit)
    }

    #[must_use]
    pub fn is_case_charging(&self) -> bool {
        Self::bit(self.bytes[7], 6)
    }

    /// A charging pod reports a stale in-ear bit, so charging masks it.
    #[must_use]
    pub fn is_pod_in_ear(&self, side: Side) -> bool {
        let bit = if self.is_current(side) { 1 } else { 3 };
        !self.is_pod_charging(side) && Self::bit(self.status(), bit)
    }

    #[must_use]
    pub fn is_both_pods_in_case(&self) -> bool {
        Self::bit(self.status(), 2)
    }

    #[must_use]
    pub fn is_lid_opened(&self) -> bool {
        !Self::bit(self.bytes[8], 3)
    }

    /// The advertised color code. It matches the `CL` field of Apple's device asset catalog.
    #[must_use]
    pub fn color(&self) -> u8 {
        self.bytes[9]
    }

    /// The packet with the possibly identifying payload zeroed, for logs.
    #[must_use]
    pub fn desensitized(&self) -> [u8; PACKET_LEN] {
        let mut bytes = self.bytes;
        bytes[SENSITIVE_RANGE].fill(0);
        bytes
    }
}
