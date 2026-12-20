//! Device models and their capabilities.

use serde::{Deserialize, Serialize};

/// Which earbud sent an advertisement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Side {
    Left,
    Right,
}

impl Side {
    #[must_use]
    pub fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

/// A value per earbud.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sides<T> {
    pub left: T,
    pub right: T,
}

impl<T> Sides<T> {
    pub fn get(&self, side: Side) -> &T {
        match side {
            Side::Left => &self.left,
            Side::Right => &self.right,
        }
    }

    pub fn get_mut(&mut self, side: Side) -> &mut T {
        match side {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Model {
    #[default]
    Unknown,
    AirPods1,
    AirPods2,
    AirPods3,
    AirPods4,
    AirPods4Anc,
    AirPods5,
    AirPodsPro,
    AirPodsPro2,
    AirPodsPro2UsbC,
    AirPodsPro3,
    AirPodsMax,
    AirPodsMaxUsbC,
    Powerbeats3,
    BeatsX,
    BeatsSolo3,
    BeatsFitPro,
}

impl Model {
    /// Every known model, for tests and resource checks.
    pub const ALL: [Self; 16] = [
        Self::AirPods1,
        Self::AirPods2,
        Self::AirPods3,
        Self::AirPods4,
        Self::AirPods4Anc,
        Self::AirPods5,
        Self::AirPodsPro,
        Self::AirPodsPro2,
        Self::AirPodsPro2UsbC,
        Self::AirPodsPro3,
        Self::AirPodsMax,
        Self::AirPodsMaxUsbC,
        Self::Powerbeats3,
        Self::BeatsX,
        Self::BeatsSolo3,
        Self::BeatsFitPro,
    ];

    /// Maps the Bluetooth product id (classic Bluetooth) or the model id of the advertisement.
    #[must_use]
    pub fn from_id(id: u16) -> Self {
        match id {
            0x2002 => Self::AirPods1,
            0x200F => Self::AirPods2,
            0x2013 => Self::AirPods3,
            0x2019 => Self::AirPods4,
            0x201B => Self::AirPods4Anc,
            0x2030 | 0x2036 => Self::AirPods5,
            0x200E => Self::AirPodsPro,
            0x2014 => Self::AirPodsPro2,
            0x2024 => Self::AirPodsPro2UsbC,
            0x2027 => Self::AirPodsPro3,
            0x200A => Self::AirPodsMax,
            0x201F | 0x202D => Self::AirPodsMaxUsbC,
            0x2003 => Self::Powerbeats3,
            0x2005 => Self::BeatsX,
            0x2006 => Self::BeatsSolo3,
            0x2012 => Self::BeatsFitPro,
            _ => Self::Unknown,
        }
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown",
            Self::AirPods1 => "AirPods 1",
            Self::AirPods2 => "AirPods 2",
            Self::AirPods3 => "AirPods 3",
            Self::AirPods4 => "AirPods 4",
            Self::AirPods4Anc => "AirPods 4 (ANC)",
            Self::AirPods5 => "AirPods 5",
            Self::AirPodsPro => "AirPods Pro",
            Self::AirPodsPro2 => "AirPods Pro 2",
            Self::AirPodsPro2UsbC => "AirPods Pro 2 (USB-C)",
            Self::AirPodsPro3 => "AirPods Pro 3",
            Self::AirPodsMax => "AirPods Max",
            Self::AirPodsMaxUsbC => "AirPods Max (USB-C)",
            Self::Powerbeats3 => "Powerbeats 3",
            Self::BeatsX => "BeatsX",
            Self::BeatsSolo3 => "Beats Solo3",
            Self::BeatsFitPro => "Beats Fit Pro",
        }
    }

    /// Over-ear headsets and the neckband earphones run on one battery and have no charging
    /// case, but their advertisements still carry left, right and case battery fields. Like iOS,
    /// they show a single battery level.
    #[must_use]
    pub fn has_single_battery(self) -> bool {
        matches!(self, Self::AirPodsMax | Self::AirPodsMaxUsbC | Self::Powerbeats3 | Self::BeatsX | Self::BeatsSolo3)
    }

    /// Only the single-battery models come without a case.
    #[must_use]
    pub fn has_charging_case(self) -> bool {
        !self.has_single_battery()
    }

    #[must_use]
    pub fn is_w1_beats(self) -> bool {
        matches!(self, Self::Powerbeats3 | Self::BeatsX | Self::BeatsSolo3)
    }

    /// The W1 Beats have no in-ear or on-head sensor, so their in-ear bits must not play or pause
    /// media.
    #[must_use]
    pub fn has_ear_detection(self) -> bool {
        !self.is_w1_beats()
    }

    /// Whether the case and lid bits are acted on. The W1 Beats have neither, so theirs are
    /// noise. AirPods Max has no case either, but its bits have always opened and closed the
    /// battery card, so they keep doing that.
    #[must_use]
    pub fn reports_lid_state(self) -> bool {
        !self.is_w1_beats()
    }
}
