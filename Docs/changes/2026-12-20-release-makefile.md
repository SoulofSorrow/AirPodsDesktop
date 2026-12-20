---
date: 2026-12-20
type: chore
scope: Makefile, scripts/release-version.sh
files: [Makefile, scripts/release-version.sh, .gitattributes, Docs/Release.md, Docs/README.md]
breaking: false
---
# Release Makefile in the shared project layout

## Context

The first `Makefile` built the project when `make` was run without a target, and its release flow
differed from the owner's other repositories (`billard-ical`, `open-log-viewer`).

## Change

- `Makefile`: `help` is the default goal and lists every target with a `##` comment. Targets:
  `configure`, `build`, `test`, `check`, `format`, `clean`, `next-version`, `bump`,
  `release-notes`, `tag`, `push-tag`, `release`, `publish`. `.NOTPARALLEL` keeps the release chain
  in order.
- `VERSION` is derived once from the last `v*.*.*` tag plus `BUMP` (`patch` by default); a version
  raised by hand in `CMakeLists.txt` and not tagged yet is released as it is.
- `release-preflight` refuses a dirty tree, an existing local or remote tag and a detached `HEAD`.
- `bump` commits `chore: release vX.Y.Z`; `push-tag` pushes branch and tag with `--atomic`.
- `publish` replaces the generated notes of the draft release with the `CHANGELOG.md` section.
- `QT_ROOT` defaults to the newest `C:/Qt/6.8.*/msvc2022_64`; `configure` stops with a clear
  message when Qt or vcpkg is missing.
- `scripts/release-version.sh`: `next`, `set`, `check`, `notes` for `CMakeLists.txt`,
  `vcpkg.json` and `CHANGELOG.md`.
- `.gitattributes`: `*.sh` and `Makefile` keep LF, which bash and make need on Windows.

## Decisions

- Bash script instead of Python: the build needs no Python, and Git for Windows brings bash.
- The draft release stays unpublished: `Docs/Release.md` asks for testing the assets first.
- `SHELL := bash` instead of `/usr/bin/env bash`: `make` is also started from `cmd`.

## Usage / Verification

```bash
make
make next-version BUMP=minor
bash scripts/release-version.sh check v0.7.1
make release
make publish VERSION=v0.7.2
```

## Follow-ups

none
