# Architecture

## Crates and folders

| Path | Role | Depends on |
| --- | --- | --- |
| `crates/apd-core` | Parses Apple proximity pairing advertisements, merges the two pods into one state (`StateManager`), tracks lid and ear transitions (`DeviceTracker`), turns state into what the popup shows (`ViewModel`, `Presentation`), settings JSON, update selection. No I/O apart from the settings file. | serde, thiserror, log |
| `crates/apd-windows` | `AdvertisementWatcher` (BLE), `BoundDevice` and `supported_paired_devices` (classic Bluetooth), `MediaController` (media sessions), `legacy::read` (registry of version 0.7), `window::show_without_activation`. Empty on other targets. | apd-core, windows-rs, winreg |
| `src-tauri` | The app (`airpods-desktop`). | both crates, Tauri and plugins, ureq |
| `src` | Vue frontend; two pages: `popup.html` and `settings.html`. | Vue, vue-i18n, @tauri-apps/api |

## Threads

| Thread | Owns | Talks through |
| --- | --- | --- |
| Main (Tauri event loop) | Windows, tray, menus | Tauri commands and events |
| `device` (`src-tauri/src/runtime.rs`) | `AdvertisementWatcher`, `BoundDevice`, `DeviceTracker`, `ViewModel`, `MediaController` | `runtime::Message` over an `mpsc` channel |
| `update` (`src-tauri/src/update.rs`) | Nothing | Checks GitHub 10 s after start, then every 24 h |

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
