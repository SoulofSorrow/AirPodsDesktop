//! Warns once when an AirPod or the case runs low, and again only after it was charged.

use crate::presentation::{BatteryPresentation, Presentation, Status};

/// At or below this level a battery counts as low, as in the battery rings.
pub const LOW: u8 = 20;
/// Above this level, or while charging, a warned battery may warn again later.
const REARM: u8 = 25;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Left,
    Right,
    Case,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Warning {
    pub part: Part,
    pub level: u8,
}

#[derive(Debug, Default)]
pub struct LowBatteryAlert {
    /// Per part: a warning was given and not re-armed yet.
    warned: [bool; 3],
}

impl LowBatteryAlert {
    /// Batteries that just ran low.
    pub fn update(&mut self, presentation: &Presentation) -> Vec<Warning> {
        if presentation.status != Status::Connected {
            return Vec::new();
        }
        let parts = [
            (Part::Left, &presentation.left_battery),
            (Part::Right, &presentation.right_battery),
            (Part::Case, &presentation.case_battery),
        ];
        let mut warnings = Vec::new();
        for (index, (part, battery)) in parts.into_iter().enumerate() {
            if let Some(warning) = self.check(index, part, battery) {
                warnings.push(warning);
            }
        }
        warnings
    }

    fn check(&mut self, index: usize, part: Part, battery: &BatteryPresentation) -> Option<Warning> {
        if !battery.visible {
            return None;
        }
        if battery.charging || battery.value > REARM {
            self.warned[index] = false;
            return None;
        }
        if battery.value > LOW || self.warned[index] {
            return None;
        }
        self.warned[index] = true;
        Some(Warning { part, level: battery.value })
    }
}
