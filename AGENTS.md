# Repository Guidelines

## Project Structure

AirPodsDesktop is a Windows tray app in Rust with Tauri 2 and a Vue 3 / TypeScript frontend.

| Path | Content |
| --- | --- |
| `crates/apd-core/` | Platform independent logic: advertisement parsing, state merging, trackers, presentation, quick connect state machine, taskbar geometry, settings, update selection. Fully tested. |
| `crates/apd-windows/` | Windows access through `windows-rs`: BLE watcher, paired devices, media sessions, audio endpoints and reconnect, silent stream, taskbar display, registry of the Qt version, window helpers. Compiles to nothing elsewhere. |
| `src-tauri/` | The app: device runtime thread, tray, popup and settings windows, commands, update check. |
| `src/` | Frontend: `popup/`, `settings/`, shared `components/`, `locales/` (also read by the tray). |
| `public/` | Converted animations (VP9 WebM with alpha) and stills (WebP). |
| `tools/` | One-time converters for animations and translations from the Qt version. |
| `docs/` | Documentation for contributors and agents; `docs/changes/` records every change set. |

Dependency direction: `apd-core` knows nothing about Windows or Tauri; `apd-windows` depends on
`apd-core` only; `src-tauri` ties both to the UI. Keep logic that can be tested without Windows in
`apd-core`.

## Commands

`make` lists all targets. The important ones: `make dev`, `make check` (what CI runs), `make build`.
On Linux, `cargo test -p apd-core`, `cargo check --target x86_64-pc-windows-msvc` and `npm test` work
without the Windows toolchain.

## Coding Style

- Rust: `cargo fmt` (`rustfmt.toml`), clippy with warnings as errors. No `unwrap` outside tests;
  errors are logged with context or returned. Comments explain why, not what.
- TypeScript: strict mode, `vue-tsc` clean. Components use `<script setup lang="ts">`.
- Python tools: ruff (`ruff.toml`) and type hints.
- No emojis in code, logs or messages. Never commit secrets.

## Commits and Pull Requests

Conventional Commits in English. Each change set gets a file in `docs/changes/` and a line in
`CHANGELOG.md`. Run `make check` before pushing.
