---
date: 2026-12-21
type: feature
scope: shortcuts, audio output, microphone, battery history
files: [crates/apd-core/src/shortcut.rs, crates/apd-core/src/battery_history.rs, crates/apd-core/src/settings.rs, crates/apd-core/src/quick_connect.rs, crates/apd-windows/src/audio.rs, crates/apd-windows/Cargo.toml, src-tauri/src/shortcuts.rs, src-tauri/src/runtime.rs, src-tauri/src/state.rs, src-tauri/src/commands.rs, src-tauri/src/lib.rs, src-tauri/src/quick_connect.rs, src-tauri/Cargo.toml, src/settings/Settings.vue, src/components/ShortcutInput.vue, src/components/BatteryChart.vue, src/shortcut.ts, src/types.ts, src/api.ts, src/locales/en.json, src/locales/de_DE.json]
breaking: false
---
# Shortcuts, default output switching, microphone muting, battery history

## Context

Four features that need no driver, chosen after it was clear that switching the noise control
mode (ANC, Transparency, Adaptive) on Windows needs a kernel driver for Apple's L2CAP protocol.

## Change

- Settings: `shortcutPopup`, `shortcutConnect` (empty = none), `autoSwitchOutput`,
  `muteMicWhenRemoved`.
- `crates/apd-core/src/shortcut.rs`: `normalize`; needs Ctrl, Alt or Super and one key A-Z, 0-9,
  F1-F24.
- `crates/apd-core/src/battery_history.rs`: `BatteryHistory` (1 sample/min, 24 h), `History` with
  `minutes_left`.
- `crates/apd-core/src/quick_connect.rs`: `request_by_shortcut`.
- `crates/apd-windows/src/audio.rs`: `default_output`, `output_named`, `output_active`,
  `set_default_output` (`IPolicyConfig`, CLSID `870af99c-171d-4f9e-af0d-e63df40c2bc9`),
  `set_microphone_mute` (`IAudioEndpointVolume`).
- `src-tauri/src/shortcuts.rs`: plugin handler and registration; `save_settings` registers before
  saving; `restore_defaults` clears the shortcuts.
- `src-tauri/src/runtime.rs`: `OutputSwitch`, microphone muting on `Wearing`, battery history
  recording each tick.
- Command `get_battery_history`; Settings > Battery (chart, time left), Settings > General
  (shortcuts), Settings > Features (two switches).
- 13 new texts in English and German.

## Decisions

- Noise control modes left out: they need a signed kernel driver (as MagicPods' MagicAAP).
- `IPolicyConfig` is undocumented but used by the Windows sound settings and stable since
  Windows 7; there is no documented API to set the default output.
- Switching back only if the user did not pick another output meanwhile.
- The battery history stays in memory: no files to grow, and it is meant for "how fast is it
  going today".
- Shortcuts are recorded by physical key position (`KeyboardEvent.code`), so German and US
  layouts give the same shortcut.

## Usage / Verification

```bash
cargo test -p apd-core   # tests/shortcut.rs, tests/battery_history.rs, tests/quick_connect.rs, tests/settings.rs
cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc -- -D warnings
npm test && npm run typecheck
```

Manual checks: see the pull request.

## Follow-ups

- Translations of the new texts for the 16 other languages.
- The battery history is lost when the app quits.
