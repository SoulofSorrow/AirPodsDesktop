---
date: 2026-12-21
type: fix
scope: ear detection, media control
files: [crates/apd-core/src/trackers.rs, crates/apd-core/src/tracker.rs, crates/apd-core/tests/trackers.rs, crates/apd-windows/src/media.rs, src-tauri/src/runtime.rs]
breaking: false
---
# Ear detection: correct resume message and diagnostic logging

## Context

A user log showed "Not resuming playback: it was paused too long ago." one minute after start,
with no pause before it. Pausing YouTube by taking an AirPod out did not work, and the log did not
show whether the AirPods were seen coming out or whether no media session was playing.

## Change

- `crates/apd-core/src/trackers.rs`: `ResumeWindow::is_pending`.
- `src-tauri/src/runtime.rs`: `on_wearing` logs "Nothing to resume: ear detection did not pause
  anything." when nothing was paused; the "too long ago" message only when a pause expired.
- `crates/apd-core/src/tracker.rs`: logs every wearing change with both in-ear flags.
- `crates/apd-windows/src/media.rs`: `MediaController::pause` logs when no session plays, with the
  registered session ids, or when none is registered.

## Decisions

- Logging at `info`: the default log level, so a user log is enough to diagnose it.

## Usage / Verification

```bash
cargo test -p apd-core --test trackers
cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc -- -D warnings
```

## Follow-ups

- Fix the cause once a log with the new lines shows it.
