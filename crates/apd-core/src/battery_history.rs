//! Battery levels of the last hours, one sample a minute, and an estimate of the time left.

use std::collections::VecDeque;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::presentation::{BatteryPresentation, Presentation, Status};

const INTERVAL: Duration = Duration::from_secs(60);
/// Samples kept: 24 hours.
const CAPACITY: usize = 24 * 60;
/// The estimate looks at this much of the recent discharge.
const ESTIMATE_WINDOW: Duration = Duration::from_secs(60 * 60);
/// Below this much discharge in the window there is nothing to extrapolate.
const MIN_DROP: f64 = 3.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    /// Seconds since 1970.
    pub time: u64,
    pub left: Option<u8>,
    pub right: Option<u8>,
    pub case: Option<u8>,
    /// Any pod charging; such samples end a discharge.
    pub charging: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct History {
    pub samples: Vec<Sample>,
    /// Minutes until the emptier pod runs out at the recent rate, if it is discharging.
    pub minutes_left: Option<u32>,
}

#[derive(Debug, Default)]
pub struct BatteryHistory {
    samples: VecDeque<Sample>,
}

fn level(battery: &BatteryPresentation) -> Option<u8> {
    battery.visible.then_some(battery.value)
}

/// Seconds since 1970 for `time`, 0 for times before it.
#[must_use]
pub fn unix_seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

impl BatteryHistory {
    /// Records the presentation, at most once a minute, only while connected.
    pub fn record(&mut self, presentation: &Presentation, now: SystemTime) {
        if presentation.status != Status::Connected {
            return;
        }
        let sample = Sample {
            time: unix_seconds(now),
            left: level(&presentation.left_battery),
            right: level(&presentation.right_battery),
            case: level(&presentation.case_battery),
            charging: presentation.left_battery.charging || presentation.right_battery.charging,
        };
        if sample.left.is_none() && sample.right.is_none() && sample.case.is_none() {
            return;
        }
        if let Some(last) = self.samples.back_mut() {
            if sample.time < last.time + INTERVAL.as_secs() {
                // Keep the newest values within the minute.
                *last = Sample { time: last.time, ..sample };
                return;
            }
        }
        self.samples.push_back(sample);
        while self.samples.len() > CAPACITY {
            self.samples.pop_front();
        }
    }

    pub fn clear(&mut self) {
        self.samples.clear();
    }

    /// Linear rate of the emptier pod over the last hour of uninterrupted discharge.
    fn minutes_left(&self) -> Option<u32> {
        let pods = |sample: &Sample| match (sample.left, sample.right) {
            (Some(left), Some(right)) => Some(left.min(right)),
            (left, right) => left.or(right),
        };
        let newest = self.samples.back()?;
        if newest.charging {
            return None;
        }
        let start = newest.time.saturating_sub(ESTIMATE_WINDOW.as_secs());
        let window: Vec<(f64, f64)> = self
            .samples
            .iter()
            .rev()
            .take_while(|sample| !sample.charging && sample.time >= start)
            .filter_map(|sample| Some((sample.time as f64, f64::from(pods(sample)?))))
            .collect();
        let (newest_time, newest_level) = *window.first()?;
        let (oldest_time, oldest_level) = *window.last()?;
        let drop = oldest_level - newest_level;
        let seconds = newest_time - oldest_time;
        if drop < MIN_DROP || seconds <= 0.0 {
            return None;
        }
        let per_minute = drop / (seconds / 60.0);
        Some((newest_level / per_minute).round() as u32)
    }

    #[must_use]
    pub fn history(&self) -> History {
        History { samples: self.samples.iter().copied().collect(), minutes_left: self.minutes_left() }
    }
}
