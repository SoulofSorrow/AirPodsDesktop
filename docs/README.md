# Documentation Index

| File | Purpose |
| --- | --- |
| `architecture.md` | Crates, threads, data flow, windows, quick connect, low audio latency, taskbar battery, settings file and logs |
| `assets.md` | Animations, stills and translations: formats and how they were converted |
| `Release.md` | Release process with the Makefile and the CI workflow |
| `Testing.md` | Manual tests per branch and the merge order of the open pull requests |
| `changes/` | One file per change set, named `YYYY-MM-DD-<short-slug>.md` |

Contributor conventions are in `AGENTS.md` at the repository root.

## Changes

| File | Purpose |
| --- | --- |
| `changes/2026-12-20-review-fixes.md` | Reliability fixes from a code review after v0.7.0 (Qt version) |
| `changes/2026-12-20-release-makefile.md` | Release Makefile in the shared project layout (Qt version) |
| `changes/2026-12-20-rust-tauri-rewrite.md` | Rewrite in Rust with Tauri and Vue |
| `changes/2026-12-21-remaining-features.md` | Quick Connect, low audio latency and taskbar battery |
| `changes/2026-12-21-proposed-features.md` | One-AirPod ear detection, resume limit, low battery warning, switching AirPods |
| `changes/2026-12-21-more-features.md` | Shortcuts, default output switching, microphone muting, battery history |
| `changes/2026-12-21-ear-detection-logging.md` | Correct resume message, logging for ear detection and media pausing |
| `changes/2026-12-21-ear-detection-settle.md` | Ear detection uses each pod's own in-ear bit and ignores short flips |
| `changes/2026-12-21-test-merge-guide.md` | Manual test plan and merge order |
| `changes/2026-12-21-settings-window-deadlock.md` | Settings window stayed white on Windows |

## Change file template

```markdown
---
date: YYYY-MM-DD
type: feature | fix | refactor | config | docs | chore
scope: <component or path>
files: [<relative/path>, ...]
breaking: false
---
# <Title>

## Context
## Change
## Decisions
## Usage / Verification
## Follow-ups
```
