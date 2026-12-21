---
date: 2026-12-21
type: fix
scope: src-tauri/src/settings_window.rs, src-tauri/src/commands.rs, src/settings/Settings.vue
files: [src-tauri/src/settings_window.rs, src-tauri/src/commands.rs, src-tauri/src/popup.rs, src/settings/Settings.vue, src/popup/Popup.vue, popup.html, settings.html, src/__tests__/Settings.test.ts, src/__tests__/Popup.test.ts]
breaking: false
---
# Settings window stays white; popup stops opening

## Context

Clicking "Bind to AirPods" in the popup opened a white settings window on Windows. The command
`open_settings` was synchronous and built the webview window on the main thread; WebView2 waits
for the event loop that the call blocks, so the window never loaded.

After that fix, a tray click sometimes no longer opened the popup once the settings window had
been used and the popup was dismissed by clicking elsewhere. The page could count itself as hidden
while Windows still showed its window; every tray click then asked it to hide again, and the page
ignored that.

## Change

- `src-tauri/src/settings_window.rs`: `open` builds a new window on a thread of its own
  (`settings-window`); an `AtomicBool` keeps a second click from building a second window.
- `src-tauri/src/commands.rs`: `open_settings` is async, so it no longer runs on the main thread.
- `src/settings/Settings.vue`: when the settings cannot be loaded, the window shows the error
  instead of staying blank, and stops loading.
- `src/__tests__/Settings.test.ts`: test for the error display.
- `src-tauri/src/popup.rs`: `request_hide` hides the window itself after 700 ms if the page did
  not; a focus loss within 400 ms of showing (the tray click itself) is ignored; show and hide are
  logged.
- `src/popup/Popup.vue`: a hide request while the sheet is already hidden hides the window.
- `popup.html`, `settings.html`: empty favicon, so WebView2 stops logging "asset not found:
  favicon.ico".

## Decisions

- A thread in `settings_window::open` instead of only an async command: the tray menu and the
  taskbar display call `open` from event handlers, which have the same problem.

## Usage / Verification

Install the build of this branch, click "Bind to AirPods" in the popup, and open the settings from
the tray menu: the window shows its content. Then, with the settings window open and closed, open
the popup from the tray, click elsewhere, and open it again, ten times. Tests A3 and A4 in
`docs/Testing.md`. The log shows "Popup shown" and "Popup hidden" for each.

## Follow-ups

none
