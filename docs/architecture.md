# Architecture

## Crates and folders

| Path | Role | Depends on |
| --- | --- | --- |
| `crates/apd-core` | Parses Apple proximity pairing advertisements, merges the two pods into one state (`StateManager`), tracks lid and ear transitions (`DeviceTracker`), turns state into what the popup shows (`ViewModel`, `Presentation`), the quick connect state machine and playback debouncing (`quick_connect`), taskbar geometry (`taskbar`), settings JSON, update selection. No I/O apart from the settings file. | serde, thiserror, log |
| `crates/apd-windows` | `AdvertisementWatcher` (BLE), `BoundDevice` and `supported_paired_devices` (classic Bluetooth), `MediaController` (media sessions), `audio` (Bluetooth audio endpoints, `Reconnector`, `other_apps_playing`, `SilentStream`), `taskbar::TaskbarDisplay`, `legacy::read` (registry of version 0.7), `window::show_without_activation`. Empty on other targets. | apd-core, windows-rs, winreg |
| `src-tauri` | The app (`airpods-desktop`). | both crates, Tauri and plugins, ureq |
| `src` | Vue frontend; two pages: `popup.html` and `settings.html`. | Vue, vue-i18n, @tauri-apps/api |

## Threads

| Thread | Owns | Talks through |
| --- | --- | --- |
| Main (Tauri event loop) | Windows, tray, menus | Tauri commands and events |
| `device` (`src-tauri/src/runtime.rs`) | `AdvertisementWatcher`, `BoundDevice`, `DeviceTracker`, `ViewModel`, `MediaController` | `runtime::Message` over an `mpsc` channel |
| `update` (`src-tauri/src/update.rs`) | Nothing | Checks GitHub 10 s after start, then every 24 h |
| `quick-connect` (`src-tauri/src/quick_connect.rs`) | `QuickConnect`, `Reconnector`, playback monitor | `quick_connect::Message` over an `mpsc` channel |
| `reconnect` (one per request) | Nothing | Lists audio devices and sends the reconnect request; the driver decides when it returns |
| `playback` | `PlaybackDebouncer` | Samples the audio sessions every 250 ms while automatic connection is on |
| `silent-stream` | `IAudioClient` | Refills a silent buffer every 50 ms while low audio latency is on and the bound device is connected |
| `taskbar` | The taskbar window and its message loop | Posts `WM_APP + 1` to redraw; recreated after an Explorer restart |

Windows callbacks (advertisement received, watcher stopped, connection changed) only send a
`Message` to the device thread, so all device state has one owner and no locks. The device thread
ticks once a second: it restarts a stopped watcher after 3 s, looks for the bound device again every
30 s while Bluetooth is unavailable, and lets the tracker expire a lost device.

## Data flow

1. BLE advertisement with Apple manufacturer data (company id 76) -> `Message::Advertisement`.
2. `DeviceTracker::on_advertisement` filters by model of the bound device and RSSI, merges, and
   returns `TrackerEvent`s: `StateUpdated`, `Disconnected`, `LidToggled`, `BothInEar`.
3. The runtime applies them: `ViewModel` update, popup on lid open (if `popupOnLidOpen`), media
   pause/resume (if `automaticEarDetection`).
4. `publish` stores the new `Presentation` in `AppState`, emits the `presentation` event and
   refreshes the tray tooltip and icon. Unchanged presentations are not sent.

## Windows

| Label | Page | Created | Notes |
| --- | --- | --- | --- |
| `popup` | `popup.html` | At start, hidden (`tauri.conf.json`) | 320x330, borderless, transparent, always on top, not in the taskbar. Placed in the bottom right corner of the work area of the monitor with the cursor. Shown with `SW_SHOWNOACTIVATE` when the case opens; with focus from the tray. Slides out after 10 s, on Escape, on focus loss, or when the case closes; held while hovered; an open case holds it up to 90 s. |
| `settings` | `settings.html` | On demand (`settings_window::open`) | Sections `general`, `features`, `device`, `about`; the section is passed as `window.__APD_SECTION__`. |

Closing all windows keeps the app in the tray (`RunEvent::ExitRequested` is prevented unless the
tray's Quit calls `app.exit(0)`). A second start shows the popup of the running instance
(single-instance plugin).

## Commands and events

Commands are in `src-tauri/src/commands.rs`, their TypeScript side in `src/api.ts`, types mirrored in
`src/types.ts`. Events: `presentation`, `settings-changed`, `update`, `popup-show`, `popup-hide`,
`settings-section`.

`save_settings` never changes `deviceAddress`; only `bind_device` and `unbind_device` do, and they
tell the device thread.

## Quick Connect

1. Tray click with `quickConnect` on, or playback starting with `audioAutoConnect` on, gives
   `QuickConnect` an event; it answers with `Action`s.
2. `Action::Start` runs on a `reconnect` thread: `audio::audio_devices` (paired Bluetooth devices
   joined with their audio endpoints by container id), then `Reconnector::request`, which sends
   `KSPROPERTY_ONESHOT_RECONNECT` of `KSPROPSETID_BtAudio` to every endpoint of the device.
3. `Reconnector` registers an `IMMNotificationClient`; an endpoint of the requested device becoming
   active completes the request. After 10 s it times out.
4. `Action::Notify`: connected devices open the battery popup; every other outcome shows a notice
   in the popup (`notice` event) without taking the focus.

A failed automatic attempt waits 30 s and for playback to start again, so a missing device is not
asked over and over.

## Low audio latency

While `lowAudioLatency` is on and the bound device has a classic connection, the device thread keeps
a `SilentStream` open on the active output whose name contains the device name. Without such an
output it retries every 10 s; it never falls back to another output.

## Taskbar battery

`taskbarBattery` (`text` or `icon`) starts a `TaskbarDisplay`: a layered child window of the
taskbar's `ReBarWindow32`, drawn with GDI text and premultiplied pixels and handed to
`UpdateLayeredWindow`. Before Windows 11 it shrinks `MSTaskSwWClass` to make room and restores it
when hidden or closed. Left click toggles the popup, right click opens the settings.

## Ear detection, resume limit and battery warning

`EarDetectionTracker` turns states into `TrackerEvent::Wearing`: with `earDetectionMode` `bothPods`
both AirPods must be in the ears, with `anyPod` one is enough. Taking them off pauses all playing
media sessions and starts a `ResumeWindow`; putting them on resumes only those sessions, and only
within `resumeLimitMinutes` (0 = always). Otherwise `MediaController::forget` drops them.

Every published presentation goes through `LowBatteryAlert`: a part at 20% or less that is not
charging warns once (`notify::low_battery`, a Windows notification through
`tauri-plugin-notification`) and re-arms when it charges or rises above 25%.

## Shortcuts, default output, microphone, battery history

- `shortcuts.rs` registers `shortcutPopup` and `shortcutConnect` with `tauri-plugin-global-shortcut`.
  `save_settings` registers new shortcuts before saving; if another app owns one, the old set is
  restored and the error is shown. `apd_core::shortcut::normalize` stores them as
  `Ctrl+Alt+Shift+Super+Key`. The connect shortcut uses `QuickConnect::request_by_shortcut`, which
  works without the tray option.
- `OutputSwitch` (device thread): with `autoSwitchOutput`, once the AirPods are connected it looks
  for the output named after them every 2 s (at most 15 times), remembers the default output and
  makes the AirPods the default for all roles (`audio::set_default_output`, the policy config
  interface the sound settings use). On disconnect it switches back, unless the user picked
  another device meanwhile or the previous one is gone.
- `muteMicWhenRemoved`: `TrackerEvent::Wearing(false)` mutes the input named after the AirPods
  (`audio::set_microphone_mute`); wearing them again unmutes it, but only if the app muted it.
- `BatteryHistory` in `AppState`: one sample a minute from the device thread's tick, 24 hours,
  in memory only; `get_battery_history` returns it with `minutes_left` (linear over the last hour
  of discharge of the emptier pod). Settings > Battery draws it.

## Known AirPods

`Settings::bind` puts the bound AirPods first in `knownDevices` (at most eight). The device thread
fills in the name of AirPods bound by version 0.7 when it finds them (`Settings::remember`). With
two or more known AirPods the tray menu has a "Switch AirPods" submenu; menu ids are
`switch:<address>`. Forgetting removes an entry without unbinding.

## Settings

File: `%APPDATA%\com.soulofsorrow.airpodsdesktop\settings.json`, written atomically (temporary file,
then rename). Fields and defaults are in `crates/apd-core/src/settings.rs`.

- Missing file: the registry values of version 0.7 (`HKCU\Software\AirPodsDesktop\AirPodsDesktop`)
  are taken over, else defaults.
- Unreadable file: kept as `settings.json.broken`, defaults are used.
- `autoRun` is applied through the autostart plugin (a `Run` registry value) and synced at start.
- `languageLocale` empty means the Windows display language; `src-tauri/src/i18n.rs` resolves it to
  one of the files in `src/locales`, by language when the region differs, else English.

## Logs

`%LOCALAPPDATA%\com.soulofsorrow.airpodsdesktop\logs\AirPodsDesktop.log`, 5 MiB per file, two old
files kept. Settings > Device > "Open logs directory" opens the folder.

## Updates

`update::check` asks `api.github.com/repos/<owner>/<repo>/releases` (from `repository` in
`Cargo.toml`), with Schannel. `apd_core::update::pick_update` ignores drafts, pre-releases unless
enabled, skipped versions and release pages outside this repository. The user downloads the
installer from the release page; there is no self-update yet.
