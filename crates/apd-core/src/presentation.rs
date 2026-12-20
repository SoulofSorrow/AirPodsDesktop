//! What the battery popup shows for a device state, following the iOS sheet.

use serde::{Deserialize, Serialize};

use crate::advertisement::{PodState, State};
use crate::model::Model;

/// Connection status of the bound device as the user sees it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    /// Bluetooth is off or the advertisement scanner is not running.
    #[default]
    Unavailable,
    Disconnected,
    /// No device is bound yet.
    Unbound,
    /// The device reports its state.
    Connected,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BatteryBadge {
    #[default]
    None,
    Left,
    Right,
    Case,
}

/// - `PodsInCase`: both pods rest in the open case: turntable video, merged ring and case ring.
/// - `OnePodOut`: one pod taken out: still picture, left and right ring and case ring.
/// - `BothPodsOut`: turntable video, left and right ring (merged when they match) and case ring.
/// - `Headset`: models with one battery and no case: turntable video, a single ring.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Scene {
    #[default]
    PodsInCase,
    OnePodOut,
    BothPodsOut,
    Headset,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatteryPresentation {
    pub visible: bool,
    pub charging: bool,
    pub value: u8,
    pub badge: BatteryBadge,
}

impl BatteryPresentation {
    fn of(pod: &PodState, badge: BatteryBadge) -> Self {
        Self::from_parts(pod.battery.value(), pod.is_charging, badge)
    }

    fn from_parts(value: Option<u8>, charging: bool, badge: BatteryBadge) -> Self {
        value.map_or_else(Self::default, |value| Self { visible: true, charging, value, badge })
    }
}

/// Pictures of the separate pods and the case, for the still scene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StillPresentation {
    pub left: String,
    pub right: String,
    pub case_box: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimationPresentation {
    /// Video of the turntable, relative to the web root.
    pub video: String,
    /// First frame of the video, shown until the video plays.
    pub poster: String,
    pub source_width: u32,
    pub source_height: u32,
    /// Horizontal centres of the pods and the case in the render, as fractions of its width.
    /// They are the turntable axes measured over every frame, so the rings sit under them.
    pub pods_center: f64,
    pub case_center: Option<f64>,
    /// Only for models with a charging case.
    pub still: Option<StillPresentation>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Presentation {
    pub status: Status,
    /// The device name, or `None` while the status is shown instead.
    pub title: Option<String>,
    pub show_bind_button: bool,
    pub animation: Option<AnimationPresentation>,
    pub scene: Scene,
    pub left_battery: BatteryPresentation,
    pub right_battery: BatteryPresentation,
    pub case_battery: BatteryPresentation,
    /// Whether the case lid is open. Only known while both pods are in the case.
    pub lid_opened: Option<bool>,
}

/// Keeps the status and the last state, and presents them.
#[derive(Debug, Clone, Default)]
pub struct ViewModel {
    status: Status,
    state: Option<State>,
}

impl ViewModel {
    pub fn update_state(&mut self, state: State) {
        self.status = Status::Connected;
        self.state = Some(state);
    }

    /// The scanner runs again.
    pub fn available(&mut self) {
        if self.status == Status::Unavailable {
            self.status = Status::Disconnected;
        }
    }

    pub fn unavailable(&mut self) {
        self.status = Status::Unavailable;
        self.state = None;
    }

    pub fn disconnect(&mut self) {
        if self.status == Status::Unbound {
            return;
        }
        self.status = Status::Disconnected;
        self.state = None;
    }

    pub fn bind(&mut self) {
        self.status = Status::Disconnected;
        self.state = None;
    }

    pub fn unbind(&mut self) {
        self.status = Status::Unbound;
        self.state = None;
    }

    #[must_use]
    pub fn status(&self) -> Status {
        self.status
    }

    #[must_use]
    pub fn state(&self) -> Option<&State> {
        self.state.as_ref()
    }

    #[must_use]
    pub fn present(&self) -> Presentation {
        let mut result = Presentation {
            status: self.status,
            show_bind_button: self.status == Status::Unbound,
            ..Presentation::default()
        };
        let Some(state) = &self.state else {
            return result;
        };

        result.title = Some(state.display_name.clone());
        result.lid_opened = state.case_box.is_both_pods_in_case.then_some(state.case_box.is_lid_opened);
        result.animation = Some(animation_presentation(state.model, state.color));

        if state.model.has_single_battery() {
            // One battery and no case: the pod and case placement bits carry nothing here.
            result.scene = Scene::Headset;
            result.right_battery = BatteryPresentation::of(&state.pods.left, BatteryBadge::None);
            return result;
        }

        let pods_in_case = u8::from(state.pods.left.is_in_case) + u8::from(state.pods.right.is_in_case);
        result.scene = match pods_in_case {
            2 => Scene::PodsInCase,
            1 => Scene::OnePodOut,
            _ => Scene::BothPodsOut,
        };

        result.left_battery = BatteryPresentation::of(&state.pods.left, BatteryBadge::Left);
        result.right_battery = BatteryPresentation::of(&state.pods.right, BatteryBadge::Right);
        if state.model.has_charging_case() {
            result.case_battery = BatteryPresentation::from_parts(
                state.case_box.battery.value(),
                state.case_box.is_charging,
                BatteryBadge::Case,
            );
        }

        // One unlabelled ring for the pair (the weaker pod, charging only if both are) while the
        // pods rest in the case, and whenever both report the same.
        let (left, right) = (result.left_battery, result.right_battery);
        let matching = left.visible && right.visible && left.value == right.value && left.charging == right.charging;
        if result.scene == Scene::PodsInCase || matching {
            if left.visible && right.visible {
                result.right_battery.value = left.value.min(right.value);
                result.right_battery.charging = left.charging && right.charging;
            } else if left.visible {
                result.right_battery = left;
            }
            result.left_battery = BatteryPresentation::default();
            result.right_battery.badge = BatteryBadge::None;
        }

        if state.case_box.is_both_pods_in_case {
            result.case_battery.badge = BatteryBadge::None;
        }
        result
    }
}

/// A model rendered in each of its colors. All colors share one framing, so the centres hold for
/// every render. `colors` lists the color codes with a render, the default color first.
struct ColorRenders {
    model: Model,
    directory: &'static str,
    source_size: (u32, u32),
    pods_center: f64,
    case_center: Option<f64>,
    colors: &'static [u8],
}

/// Generated from Apple's device asset catalog: a color's `CL` code is what the device
/// advertises. Centres are the mean turntable axes over all frames.
const COLOR_RENDERS: &[ColorRenders] = &[
    // 16 Silver, 2 Red, 3 Blue, 15 Dark Grey, 17 Green
    ColorRenders {
        model: Model::AirPodsMax,
        directory: "AirPods_Max",
        source_size: (320, 432),
        pods_center: 0.5,
        case_center: None,
        colors: &[16, 2, 3, 15, 17],
    },
    // 19 Silver, 18 Black, 20 Blue, 21 Orange, 22 Purple
    ColorRenders {
        model: Model::AirPodsMaxUsbC,
        directory: "AirPods_Max_USB_C",
        source_size: (320, 432),
        pods_center: 0.5,
        case_center: None,
        colors: &[19, 18, 20, 21, 22],
    },
    ColorRenders {
        model: Model::BeatsFitPro,
        directory: "Beats_Fit_Pro",
        source_size: (896, 448),
        pods_center: 0.195,
        case_center: Some(0.748),
        colors: &[1, 0, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13],
    },
    ColorRenders {
        model: Model::BeatsSolo3,
        directory: "Beats_Solo3",
        source_size: (336, 448),
        pods_center: 0.5,
        case_center: None,
        colors: &[
            9, 0, 1, 6, 7, 8, 14, 15, 18, 19, 20, 21, 27, 29, 32, 33, 34, 35, 37, 42, 46, 47, 61, 62, 63, 64, 91, 92,
        ],
    },
    ColorRenders {
        model: Model::Powerbeats3,
        directory: "Powerbeats_3",
        source_size: (368, 432),
        pods_center: 0.5,
        case_center: None,
        colors: &[1, 0, 11, 12, 13, 18, 19, 20, 21, 23, 32, 33, 34, 35, 37],
    },
    ColorRenders {
        model: Model::BeatsX,
        directory: "Beats_X",
        source_size: (352, 384),
        pods_center: 0.5,
        case_center: None,
        colors: &[1, 0, 3, 5, 27, 29, 37, 65, 73],
    },
];

/// Every color code with a render of its own for `model`, default color first.
#[must_use]
pub fn animation_colors(model: Model) -> Vec<u8> {
    COLOR_RENDERS
        .iter()
        .find(|renders| renders.model == model)
        .map_or_else(|| vec![0], |renders| renders.colors.to_vec())
}

/// The render of `model` in `color`. A color without a render of its own falls back to the
/// model's default color. The white-only AirPods share one render per generation.
#[must_use]
pub fn animation_presentation(model: Model, color: u8) -> AnimationPresentation {
    if let Some(renders) = COLOR_RENDERS.iter().find(|renders| renders.model == model) {
        let shown = if renders.colors.contains(&color) { color } else { renders.colors[0] };
        return build(
            &format!("{}/{shown}", renders.directory),
            renders.source_size,
            renders.pods_center,
            renders.case_center,
        );
    }

    let (name, size, pods, case) = match model {
        Model::AirPods2 => ("AirPods_2", (800, 400), 0.261, 0.732),
        Model::AirPods3 => ("AirPods_3", (900, 450), 0.217, 0.776),
        Model::AirPods4 => ("AirPods_4", (900, 450), 0.233, 0.755),
        Model::AirPods4Anc | Model::AirPods5 => ("AirPods_4_ANC", (900, 450), 0.233, 0.755),
        Model::AirPodsPro => ("AirPods_Pro", (900, 450), 0.209, 0.762),
        Model::AirPodsPro2 | Model::AirPodsPro2UsbC => ("AirPods_Pro_2", (900, 450), 0.212, 0.756),
        Model::AirPodsPro3 => ("AirPods_Pro_3", (900, 450), 0.210, 0.733),
        _ => ("AirPods_1", (800, 400), 0.261, 0.732),
    };
    build(name, size, pods, Some(case))
}

fn build(name: &str, (width, height): (u32, u32), pods_center: f64, case_center: Option<f64>) -> AnimationPresentation {
    // Models without a charging case have no still scene.
    let still = case_center.map(|_| StillPresentation {
        left: format!("stills/{name}/L.webp"),
        right: format!("stills/{name}/R.webp"),
        case_box: format!("stills/{name}/Case.webp"),
    });
    AnimationPresentation {
        video: format!("animations/{name}.webm"),
        poster: format!("animations/{name}.webp"),
        source_width: width,
        source_height: height,
        pods_center,
        case_center,
        still,
    }
}
