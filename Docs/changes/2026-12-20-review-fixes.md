---
date: 2026-12-20
type: fix
scope: Source/Core, Source/Gui, vcpkg.json
files:
  - CMake/InstallerCloseRunningApp.nsh.in
  - CLAUDE.md
  - Docs/Release.md
  - Source/Application.cpp
  - Source/Core/AirPods.cpp
  - Source/Core/AirPods.h
  - Source/Core/AirPodsStateManager.cpp
  - Source/Core/Bluetooth_win.cpp
  - Source/Core/Bluetooth_win.h
  - Source/Core/GlobalMedia_win.cpp
  - Source/Core/LowAudioLatency.cpp
  - Source/Core/LowAudioLatency.h
  - Source/Core/Settings.cpp
  - Source/Core/Update.cpp
  - Source/Core/Update.h
  - Source/Error.cpp
  - Source/Gui/SettingsWindow.cpp
  - Source/Gui/TaskbarStatus.cpp
  - Source/Gui/TaskbarStatus.h
  - Source/Gui/TrayIcon.cpp
  - Source/Gui/TrayIcon.h
  - Source/Helper.h
  - Source/Logger.cpp
  - Source/Opts.cpp
  - Source/Utils.h
  - Tests/AirPodsDomainTests.cpp
  - Tests/UiRenderingTests.cpp
  - vcpkg.json
breaking: false
---
# Reliability fixes from a code review

## Context

A review of commit `8905c61` (after v0.7.0) found failures in Windows edge cases: lost bindings,
failing updates, slow or unsafe shutdown, and features that act on the wrong device or session.

## Change

| Area | Before | Now |
| --- | --- | --- |
| Binding (`Core::AirPods::Manager`) | A failed device lookup set `device_address` to 0 | The lookup repeats every 30 s (`kDeviceLookupRetryInterval`). `BoundDeviceUnavailable` fires only when `LookUpPairedDevice` reports `unpaired`: radio on and every paired device read |
| Update download (`OpenFileForDownload`) | UTF-8 path opened in the ANSI code page, failed for user names with umlauts | Wide path; open and write errors are checked. `WriteStackTraceFile` uses a wide path too |
| Update requests (`GetFromApi`) | No timeout; quitting waited for them | 5 s connect and 15 s total timeout, cancelled through `std::stop_token`. Downloads abort below 1 KiB/s for 30 s |
| `Helper::Timer` | `Stop()` could miss its wake-up and block for a whole interval | Waits on `std::condition_variable_any` with the stop token. Unused `ConWorker` and `IsFutureReady` are removed |
| Downloaded installers | Stayed in the temporary directory | Stored in `AirPodsDesktop-update-XXXXXX`, removed by `RemoveDownloadedInstallers` at the next start |
| Portable copies | The updater ran the installer, which added a second copy | `IsPortableInstallation` (no `Uninstall.exe` beside the executable) leads to the release page |
| `AdvertisementWatcher` | Handlers could run on a destroyed object | Handlers are revoked and go through `HandlerGuard`; the destructor waits for running ones |
| Log file | Unlimited size, two warnings per foreign AirPods packet | `rotating_file_sink_mt`, 5 MiB per file, two old files; rejected packets are logged at trace level |
| Low audio latency | Stream stayed on the output that was the default at start | Plays on the endpoint whose description contains the bound device's Bluetooth name (`FindOutputFor`), else on the default output; re-chosen on `QMediaDevices::audioOutputsChanged` |
| Taskbar status | Gone after an Explorer restart | `OnUpdateTimer` detects the new taskbar and attaches a new native window |
| Ear detection | Paused only the current media session | Pauses and resumes every playing session; a refused request is no longer counted as paused. QQMusic, NetEase and KuGou get no play key press when they have a session (`HasMediaSession`) |
| Single instance | One instance for all signed-in users | `Local\` mutex decides; the `Global\` mutex stays as a marker. The installer checks both |
| Tray status | "Waiting for Binding" remained after binding | `TrayIcon::Bind()` |
| Restore Defaults | Removed the bound device | Keeps `device_address` and `tray_quick_connect_device_id` |
| Dependencies | vcpkg baseline of 2021-12 (curl 7.80.0, cpr 1.7.2) | Baseline `2026.10.16` (curl 8.23.0, cpr 1.14.2); `magic_enum` include and `cxxopts` exception type adapted |

## Decisions

- Unbind only when the radio is on and the enumeration read every paired device; anything else may
  be temporary. Rejected: never unbinding, which left unpaired AirPods in "Disconnected" with no
  "Bind" button. Rejected: clearing after N failures, which still fires while the adapter is off.
- Keep the `Global\` mutex: `CMake/InstallerCloseRunningApp.nsh.in` looks for it.
- Detect portable copies by `Uninstall.exe`: rejected a build flag, because the installer and the
  ZIP are packaged from the same build.
- Keep the chosen devices on Restore Defaults: rejected a confirmation dialog, which would need new
  strings in 17 translations.

## Usage / Verification

```powershell
cmake --build Build --config RelWithDebInfo
ctest --test-dir Build -C RelWithDebInfo --output-on-failure
```

New tests: `DownloadsToNonAsciiPaths`, `RemovesDownloadedInstallers`,
`DetectsPortableInstallations`, `StopsTimersPromptly`, `BindingReplacesTheWaitingTrayStatus`,
`RestoringDefaultsKeepsTheChosenDevices`, `SkipsMediaPlayersWithASession`,
`ChoosesTheBoundAudioOutput`.

Checked without a Windows build:

- The changed files were syntax-checked with MinGW GCC 13 against C++/WinRT headers, with the old
  and the new library versions.
- `Source/Core/Update.cpp` and `Helper::Timer` were run on Linux against a server that never
  answers: stopping the update check took 0.3 s.

Not checked: MSVC build, the Qt Test suites, AirPods hardware, and building the new vcpkg baseline.

Manual checks on Windows:

1. Start with the Bluetooth adapter off, turn it on: the device connects within 30 s, still bound.
   Remove the AirPods in the Windows Bluetooth settings: the app returns to "Waiting for Binding".
2. Restart `explorer.exe` with the taskbar battery enabled: the battery comes back within 2 s.
3. Play media in two applications and take both pods out: both pause and later resume.
4. With speakers as the default output, connect the AirPods with low audio latency on: the
   stream plays on the AirPods (volume mixer).
5. Play in QQMusic, NetEase or KuGou and take the pods out: playback pauses and stays paused.

## Follow-ups

- The updater does not verify an Authenticode signature. The releases are not signed yet; see
  "Optional Code-Signing Secrets" in `Docs/Release.md`.
- Setup closes copies of other users only through the `Global\` marker, i.e. the first user's copy.
- `Core::Bluetooth::Device` still revokes its WinRT handlers without waiting for running ones.
