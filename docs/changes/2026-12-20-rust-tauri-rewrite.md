---
date: 2026-12-20
type: refactor
scope: whole repository (branch rust-rewrite)
files: [Cargo.toml, crates/apd-core, crates/apd-windows, src-tauri, src, public, tools, package.json, Makefile, scripts/release-version.sh, .github/workflows/windows.yml, docs]
breaking: true
---
# Rewrite in Rust with Tauri and Vue

## Context

The Qt version shipped about 300 MB: Qt, FFmpeg and 172 MB of AVI animations. The rewrite replaces
Qt with Tauri 2 (system WebView2) and the C++ code with Rust, and shrinks the animations. Scope of
this change set is the core: Bluetooth detection, battery popup, tray, ear detection, lid popup,
settings, autostart and the update check.

## Change

- `crates/apd-core`: port of `Source/Core` advertisement parsing, `StateManager`, lid and ear
  trackers, `ViewModel`/presentation, settings and update selection, with the tests and trace
  fixtures of the Qt version.
- `crates/apd-windows`: BLE watcher, paired devices with connection events, media sessions,
  registry of version 0.7, `show_without_activation`.
- `src-tauri`: device runtime thread (`runtime.rs`), tray with battery tooltip and optional level on
  the icon (`tray.rs`, `battery_icon.rs`), popup placement (`popup.rs`), settings window,
  commands, update check with Schannel (`update.rs`), locale resolution shared with the frontend
  (`i18n.rs`), settings migration and logging (`lib.rs`).
- `src`: popup (`popup/Popup.vue`, `components/DeviceView.vue`, `components/BatteryRing.vue`,
  `layout.ts`) and settings (`settings/Settings.vue`); geometry and colors measured from the Qt UI.
- `public`: VP9 WebM with alpha and WebP posters and stills, see `docs/assets.md`.
- `src/locales`: 18 JSON locales converted from the Qt `.ts` files.
- Removed: `Source/`, `Tests/`, `CMake/`, `CMakeLists.txt`, `vcpkg.json`, clang-format files,
  `README-CN.md`, `README-TW.md`, `Docs/Build.md`, `Docs/AudioAutoConnect.md`; `Docs/` renamed to
  `docs/`.
- `Makefile`, `scripts/release-version.sh`, `.github/workflows/windows.yml`, `.pre-commit-config.yaml`,
  `.editorconfig`, `.gitignore` rewritten for Cargo and npm.

## Decisions

- Tauri over a native Rust GUI: the popup animation and theming are much simpler in a WebView, and
  WebView2 ships with Windows 11.
- One device thread fed by a channel instead of locks around WinRT callbacks: no data races, and the
  tracker stays a plain struct that `apd-core` tests drive with a simulated clock.
- VP9 with alpha instead of a chroma key in the frontend: the knockout runs once at conversion, with
  the same algorithm as before.
- `ureq` with native TLS instead of rustls: uses the Windows certificate store, no C crypto library to
  build.
- Update check only, no self-update: the Tauri updater needs a signing key the user has to create.
- Per-user NSIS installer: no administrator rights; it does not remove version 0.7, see `README.md`.
- System font (Segoe UI) instead of bundled Inter and Noto Sans TC.

## Usage / Verification

```bash
make check                                   # fmt, clippy, vue-tsc, cargo test, vitest
cargo check --workspace --target x86_64-pc-windows-msvc   # from Linux
make build                                   # installer on Windows
```

Verified on Linux: `cargo test -p apd-core` (50 tests), `vitest` (9 tests, including the popup's
hide timers), clippy with `-D warnings` for
`x86_64-pc-windows-msvc`, the pure `src-tauri` modules (`battery_icon`, `i18n`), `vue-tsc`, and screenshots of the popup and settings in Chromium with mocked commands. The app itself and the
installer were not run on Windows yet.

## Follow-ups

- Quick Connect, taskbar battery and low audio latency mode from version 0.7.
- Signed self-update with the Tauri updater.
- Code signing of the installer.
- The `src-tauri` tests run only on Windows (Tauri needs WebKitGTK on Linux).
- AirPods 4 and AirPods 4 ANC share identical source animations.
