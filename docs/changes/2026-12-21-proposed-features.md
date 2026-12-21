---
date: 2026-12-21
type: feature
scope: ear detection, notifications, device switching, README
files: [crates/apd-core/src/trackers.rs, crates/apd-core/src/tracker.rs, crates/apd-core/src/battery_alert.rs, crates/apd-core/src/settings.rs, crates/apd-windows/src/media.rs, src-tauri/src/runtime.rs, src-tauri/src/notify.rs, src-tauri/src/commands.rs, src-tauri/src/tray.rs, src-tauri/src/lib.rs, src-tauri/Cargo.toml, src/settings/Settings.vue, src/types.ts, src/api.ts, src/locales/en.json, src/locales/de_DE.json, tools/convert-translations/convert.py, README.md, README.de.md]
breaking: false
---
# One-AirPod ear detection, resume limit, low battery warning, switching AirPods

## Context

The review of version 0.7 proposed: ear detection that works with one AirPod, a time limit for
resuming playback, a low battery warning, binding and switching several AirPods (upstream issue
#200), and a list of supported devices in the README.

## Change

- `crates/apd-core/src/trackers.rs`: `EarDetectionMode` (`bothPods`, `anyPod`),
  `EarDetectionTracker::set_mode`, `ResumeWindow`.
- `crates/apd-core/src/tracker.rs`: `TrackerEvent::BothInEar` renamed to `Wearing`;
  `DeviceTracker::set_ear_detection_mode`.
- `crates/apd-core/src/battery_alert.rs`: `LowBatteryAlert` (warn at 20% or less, re-arm when
  charging or above 25%).
- `crates/apd-core/src/settings.rs`: `earDetectionMode`, `resumeLimitMinutes` (0 = always),
  `lowBatteryWarning` (default on), `knownDevices` (up to 8), `Settings::bind`, `forget`,
  `remember`, `resume_limit`.
- `crates/apd-windows/src/media.rs`: `MediaController::forget`.
- `src-tauri`: `notify.rs` (Windows notification via `tauri-plugin-notification`), runtime applies
  the mode, the resume limit and the alert; commands `bind_device(address, name)` and
  `forget_device`; tray submenu "Switch AirPods".
- Frontend: Settings > Features (mode, resume limit, warning), Settings > Device (known AirPods with
  switch and forget).
- Translations: 17 new keys in English and German; other languages fall back to English.
  `tools/convert-translations/convert.py` now keeps keys that are not in the Qt catalogs.
- README: supported devices, new features.

## Decisions

- `anyPod` is a mode, not a replacement: with two AirPods it does not pause when one comes out,
  which some users rely on.
- The resume limit defaults to "always", so behaviour does not change on update.
- The low battery warning defaults to on and fires once per discharge, so it cannot nag.
- Known AirPods are kept in the settings instead of watching all paired AirPods at once: the
  tracker follows one model at a time, switching is explicit.

## Usage / Verification

```bash
cargo test -p apd-core   # tests/trackers.rs, tests/battery_alert.rs, tests/settings.rs
cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc -- -D warnings
npm test && npm run typecheck
```

Manual checks are in `docs/Testing.md` on branch `docs/test-merge-guide`.

## Follow-ups

- Translations of the new keys for the 16 other languages.
- Notifications from a dev build (`make dev`) show as "PowerShell"; the installed app shows its own
  name.
