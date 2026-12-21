---
date: 2026-12-21
type: fix
scope: ear detection
files: [crates/apd-core/src/trackers.rs, crates/apd-core/src/tracker.rs, crates/apd-core/tests/trackers.rs]
breaking: false
---
# Ear detection: ignore wearing changes that flip back within a second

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
- Tests: `wearing_settle_reports_only_lasting_changes`,
  `device_tracker_ignores_wearing_that_flips_back`; `device_tracker_reports_state_lid_and_ears`
  now ticks past the settle time.

## Decisions

- 1 s delay: Apple pauses at once, but a pause one second later is barely noticeable and
  removes the flicker. Longer would feel slow.
- Not taking each pod's in-ear bit only from its own report: a pod in the closed case stops
  advertising, so its last own report would say "in ear" until it expires (upstream trace #86
  test shows the newer report of the other pod is right).

## Usage / Verification

```bash
cargo test -p apd-core --test trackers
```

Manual: with a video playing, take one or both AirPods out: pause after about one second;
close the case with the AirPods in it: the video does not stop and start again.

## Follow-ups

- The right AirPod never reported "in ear" in the user log; check with a log from this version.
