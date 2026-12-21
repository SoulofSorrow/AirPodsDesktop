---
date: 2026-12-21
type: fix
scope: ear detection
files: [crates/apd-core/src/trackers.rs, crates/apd-core/src/tracker.rs, crates/apd-core/src/state_manager.rs, crates/apd-core/tests/trackers.rs, crates/apd-core/tests/state_manager.rs]
breaking: false
---
# Ear detection: each pod reports its own in-ear state; short flips are ignored

## Context

A user log (AirPods Pro 2, Brave, "any AirPod" mode) showed "off" and "on" alternating several
times a second, each pausing and resuming the video. Closing the case paused a playing video for
a moment. The two AirPods advertise in turn, and a report can carry an old in-ear bit.

## Change

- `crates/apd-core/src/trackers.rs`: `WEARING_SETTLE` (1 s) and `WearingSettle`: a wearing change
  is reported once it held for 1 s; a change back to the reported value cancels it.
- `crates/apd-core/src/tracker.rs`: `DeviceTracker` feeds raw changes into `WearingSettle` and
  emits `TrackerEvent::Wearing` from `on_advertisement` or `tick`. Logs "Ear detection sees: ..."
  for each raw change and "Ear detection: AirPods on/off." for each reported one. Changing the
  mode, disconnecting and unbinding reset it.
- `crates/apd-core/src/state_manager.rs`: `update_state` takes each pod's `is_in_ear` from that
  pod's own report, unless the other pod's report is more than `OWN_REPORT_MAX_LAG` (3 s) newer.
  A second log showed it: with only the left pod worn, the left pod reported "left in", the right
  pod (in the hand) reported "both out", alternating every half second; the same with the right.
- Tests: `a_pod_in_the_hand_does_not_overrule_the_worn_one`,
  `a_pod_that_went_silent_yields_to_the_newer_report`; `accepts_unknown_rssi_from_tracked_address`
  now expects the left pod's own report to count.
- Tests: `wearing_settle_reports_only_lasting_changes`,
  `device_tracker_ignores_wearing_that_flips_back`; `device_tracker_reports_state_lid_and_ears`
  now ticks past the settle time.

## Decisions

- 1 s delay: Apple pauses at once, but a pause one second later is barely noticeable and
  removes the flicker. Longer would feel slow.
- Own report with a 3 s limit: a pod put into the closed case stops advertising, so its last own
  report must not count for long. The upstream trace replays (#86) still pass.

## Usage / Verification

```bash
cargo test -p apd-core --test trackers
```

Manual: with a video playing, take one or both AirPods out: pause after about one second;
close the case with the AirPods in it: the video does not stop and start again.

## Follow-ups

- none
