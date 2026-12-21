---
date: 2026-12-21
type: fix
scope: src-tauri/src/settings_window.rs, src-tauri/src/commands.rs, src/settings/Settings.vue
files: [src-tauri/src/settings_window.rs, src-tauri/src/commands.rs, src/settings/Settings.vue, src/__tests__/Settings.test.ts]
breaking: false
---
# Settings window stays white

## Context

Clicking "Bind to AirPods" in the popup opened a white settings window on Windows. The command
`open_settings` was synchronous and built the webview window on the main thread; WebView2 waits
for the event loop that the call blocks, so the window never loaded.

## Change

- `src-tauri/src/settings_window.rs`: `open` builds a new window on a thread of its own
  (`settings-window`); an `AtomicBool` keeps a second click from building a second window.
- `src-tauri/src/commands.rs`: `open_settings` is async, so it no longer runs on the main thread.
- `src/settings/Settings.vue`: when the settings cannot be loaded, the window shows the error
  instead of staying blank, and stops loading.
- `src/__tests__/Settings.test.ts`: test for the error display.

## Decisions

- A thread in `settings_window::open` instead of only an async command: the tray menu and the
  taskbar display call `open` from event handlers, which have the same problem.

## Usage / Verification

Install the build of this branch, click "Bind to AirPods" in the popup, and open the settings from
the tray menu: the window shows its content. Test A3 in `docs/Testing.md`.

## Follow-ups

none
