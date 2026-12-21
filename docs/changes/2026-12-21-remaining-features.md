---
date: 2026-12-21
type: feature
scope: quick connect, low audio latency, taskbar battery
files: [crates/apd-core/src/quick_connect.rs, crates/apd-core/src/taskbar.rs, crates/apd-core/src/settings.rs, crates/apd-windows/src/audio.rs, crates/apd-windows/src/taskbar.rs, crates/apd-windows/src/lib.rs, src-tauri/src/quick_connect.rs, src-tauri/src/taskbar.rs, src-tauri/src/runtime.rs, src-tauri/src/tray.rs, src-tauri/src/commands.rs, src-tauri/src/state.rs, src-tauri/src/lib.rs, src/popup/Popup.vue, src/settings/Settings.vue, src/types.ts, src/api.ts, src/locales, tools/convert-translations/convert.py]
breaking: false
---
# Quick Connect, low audio latency and taskbar battery

## Context

The rewrite (`2026-12-20-rust-tauri-rewrite.md`) left out three features of version 0.7: Quick
Connect with automatic connection on playback, low audio latency, and the battery in the taskbar.

## Change

- `crates/apd-core/src/quick_connect.rs`: `QuickConnect`, a port of `Core::QuickConnect::Controller`
  as a state machine that returns `Action`s (`Start`, `Notify`, `StopObserving`) instead of running
  threads; `PlaybackDebouncer` from `Core::GlobalMedia::PlaybackMonitor`.
- `crates/apd-core/src/taskbar.rs`: `layout`, `restored_task_buttons` (from `Gui::TaskbarGeometry`)
  and `rows` for the display content.
- `crates/apd-core/src/settings.rs`: `quickConnect`, `audioAutoConnect`, `quickConnectDevice`,
  `lowAudioLatency`, `taskbarBattery` (`disable`, `text`, `icon`); taken over from the registry
  values `tray_quick_connect_enabled`, `audio_auto_connect_enabled`,
  `tray_quick_connect_device_id`, `low_audio_latency`, `battery_on_taskbar`.
- `crates/apd-windows/src/audio.rs`: `audio_devices`, `Reconnector` (one-shot reconnect through
  `IKsControl`, `IMMNotificationClient` for endpoint states), `other_apps_playing` (audio sessions
  of other processes), `SilentStream` (shared-mode WASAPI stream with silent buffers).
- `crates/apd-windows/src/taskbar.rs`: `TaskbarDisplay`, a layered child window of the taskbar band
  with its own thread and message loop.
- `src-tauri/src/quick_connect.rs`: controller thread, reconnect worker threads, playback monitor,
  outcome display; `src-tauri/src/taskbar.rs`: display lifecycle; `runtime.rs`: silent stream
  while the bound device is connected; `tray.rs`: a click goes to quick connect when it is on.
- Commands: `list_audio_devices`. Events: `notice`.
- Frontend: notice line in the popup, new rows in Settings > General and Settings > Features.
- `src/locales`: 19 new keys, converted from the Qt catalogs.

## Decisions

- Outcome messages in the popup instead of the custom notification window of 0.7: one window less,
  and the popup is already placed next to the tray.
- Right click on the taskbar display opens the settings; 0.7 opened the tray menu, which Tauri cannot
  open programmatically from another window.
- The silent stream only goes to the output named after the bound device and never falls back to
  the default output (0.7 did), so it cannot keep the speakers awake by mistake.
- Silent buffers (`AUDCLNT_BUFFERFLAGS_SILENT`) instead of playing a silent MP3: same effect without
  a media stack.

## Usage / Verification

```bash
cargo test -p apd-core          # includes tests/quick_connect.rs (15) and tests/taskbar.rs (4)
cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc -- -D warnings
npm test && npm run typecheck   # includes the popup notice test
```

Manual checks on Windows:

1. Settings > Features: choose the device, turn on quick connect, disconnect the headphones in
   Windows, click the tray icon: the popup shows "Connecting to ..." and then the batteries.
2. Turn on automatic connection, disconnect, start a video: the headphones connect.
3. Turn on low audio latency: the log shows "silent stream open on ..." after the AirPods connect.
4. Settings > General: battery on taskbar as text and as icon, light and dark taskbar, after
   restarting Explorer (`taskkill /f /im explorer.exe && start explorer`).

## Follow-ups

- All Windows parts are compile-checked only; they need the manual checks above.
- On Windows 11 the taskbar band can be hidden behind the XAML taskbar; if the display does not
  appear there, a floating window next to the tray is the fallback to build.
