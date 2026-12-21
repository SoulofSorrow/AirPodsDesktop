//! Platform-independent core of AirPodsDesktop.
//!
//! Everything here is pure logic: it parses the Apple Continuity "proximity pairing"
//! advertisements, merges the reports of both earbuds into one device state, decides when the
//! case lid opened or both pods went into the ears, and maps that state to what the battery
//! popup shows. The Windows layer feeds raw advertisements and connection changes in and acts on
//! the resulting events.

pub mod advertisement;
pub mod battery_alert;
pub mod battery_history;
pub mod model;
pub mod presentation;
pub mod protocol;
pub mod quick_connect;
pub mod settings;
pub mod shortcut;
pub mod state_manager;
pub mod taskbar;
pub mod tracker;
pub mod trackers;
pub mod update;

pub use advertisement::{AdvState, Advertisement, Battery, CaseState, PodState, PodsState, RawAdvertisement, State};
pub use model::{Model, Side};
pub use state_manager::{Intervals, StateManager, UpdateEvent};
pub use tracker::{DeviceTracker, TrackerEvent};
