//! One parsed advertisement and the device state it reports.

use serde::{Deserialize, Serialize};

use crate::model::{Model, Side};
use crate::protocol::ProximityPacket;

/// Windows reports this RSSI when the radio has no measurement for the packet.
pub const RSSI_UNAVAILABLE: i16 = -127;

/// An advertisement as the Bluetooth layer received it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawAdvertisement {
    /// Random, rotating Bluetooth LE address of the sending earbud.
    pub address: u64,
    pub rssi: i16,
    /// Manufacturer data of Apple's company id.
    pub apple_data: Vec<u8>,
}

/// Battery level in percent, or unavailable.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Battery(pub Option<u8>);

impl Battery {
    pub const LOW_THRESHOLD: u8 = 20;

    #[must_use]
    pub fn available(self) -> bool {
        self.0.is_some()
    }

    #[must_use]
    pub fn value(self) -> Option<u8> {
        self.0
    }

    #[must_use]
    pub fn is_low(self) -> bool {
        self.0.is_some_and(|value| value <= Self::LOW_THRESHOLD)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PodState {
    pub battery: Battery,
    pub is_charging: bool,
    pub is_in_ear: bool,
    /// The advertisement only says "both in case"; a pod that charges while not in an ear is the
    /// one still sitting in the case.
    pub is_in_case: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaseState {
    pub battery: Battery,
    pub is_charging: bool,
    pub is_both_pods_in_case: bool,
    pub is_lid_opened: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PodsState {
    pub left: PodState,
    pub right: PodState,
}

impl PodsState {
    #[must_use]
    pub fn get(&self, side: Side) -> &PodState {
        match side {
            Side::Left => &self.left,
            Side::Right => &self.right,
        }
    }
}

/// The merged state of one device.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub model: Model,
    /// Advertised color code, see [`ProximityPacket::color`].
    pub color: u8,
    pub pods: PodsState,
    pub case_box: CaseState,
    pub display_name: String,
}

/// The state one advertisement reports, plus the earbud that sent it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvState {
    pub state: State,
    pub side: Side,
}

/// A parsed advertisement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Advertisement {
    address: u64,
    rssi: i16,
    packet: ProximityPacket,
    adv_state: AdvState,
}

impl Advertisement {
    /// Parses an advertisement, or returns `None` when it is no proximity pairing packet.
    #[must_use]
    pub fn parse(raw: &RawAdvertisement) -> Option<Self> {
        let packet = ProximityPacket::parse(&raw.apple_data)?;
        let model = packet.model();
        let side = packet.broadcast_side();

        let pod = |side: Side| PodState {
            battery: Battery(packet.pod_battery(side).map(|tenths| tenths * 10)),
            is_charging: packet.is_pod_charging(side),
            is_in_ear: packet.is_pod_in_ear(side),
            is_in_case: false,
        };
        let mut state = State {
            model,
            color: packet.color(),
            pods: PodsState { left: pod(Side::Left), right: pod(Side::Right) },
            case_box: CaseState {
                battery: Battery(packet.case_battery().map(|tenths| tenths * 10)),
                is_charging: packet.is_case_charging(),
                is_both_pods_in_case: packet.is_both_pods_in_case(),
                is_lid_opened: packet.is_lid_opened(),
            },
            display_name: String::new(),
        };

        let both_in_case = state.case_box.is_both_pods_in_case;
        for pod in [&mut state.pods.left, &mut state.pods.right] {
            pod.is_in_case = both_in_case || (pod.is_charging && !pod.is_in_ear);
        }

        if model.has_single_battery() {
            // Prefer the field of the side that sent this advertisement, then the other one.
            // Both pod slots carry the headset battery so merging stays side-agnostic.
            let primary = state.pods.get(side).clone();
            let secondary = state.pods.get(side.other()).clone();
            let headset = if primary.battery.available() { primary } else { secondary };
            state.pods.left = headset.clone();
            state.pods.right = headset;
            state.case_box.battery = Battery::default();
            state.case_box.is_charging = false;
        }

        if !model.reports_lid_state() {
            // Neither a lid to open nor a case to rest in, so stray case bits must not pop the
            // battery card up.
            state.case_box.is_both_pods_in_case = false;
            state.case_box.is_lid_opened = false;
            state.pods.left.is_in_case = false;
            state.pods.right.is_in_case = false;
        }
        if !model.has_ear_detection() {
            state.pods.left.is_in_ear = false;
            state.pods.right.is_in_ear = false;
        }

        Some(Self { address: raw.address, rssi: raw.rssi, packet, adv_state: AdvState { state, side } })
    }

    #[must_use]
    pub fn address(&self) -> u64 {
        self.address
    }

    #[must_use]
    pub fn rssi(&self) -> i16 {
        self.rssi
    }

    #[must_use]
    pub fn adv_state(&self) -> &AdvState {
        &self.adv_state
    }

    #[must_use]
    pub fn state(&self) -> &State {
        &self.adv_state.state
    }

    #[must_use]
    pub fn side(&self) -> Side {
        self.adv_state.side
    }

    /// The raw packet with the possibly identifying payload zeroed, for logs.
    #[must_use]
    pub fn desensitized_hex(&self) -> String {
        self.packet.desensitized().iter().map(|byte| format!("{byte:02x}")).collect::<Vec<_>>().join(" ")
    }
}

/// The name shown for a device: its Bluetooth name without the "Find My" suffix, or the model
/// name when the Bluetooth name is empty or just the generic name of another model generation.
#[must_use]
pub fn resolve_display_name(device_name: &str, model: Model) -> String {
    let name = device_name.replace(" - Find My", "");
    let is_default_model_name =
        (model == Model::AirPodsMaxUsbC && name == "AirPods Max") || (model == Model::AirPods5 && name == "AirPods");
    if name.is_empty() || is_default_model_name {
        model.name().to_owned()
    } else {
        name
    }
}
