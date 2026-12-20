# Release Process

GitHub Actions (`.github/workflows/windows.yml`) lints, tests and builds the NSIS installer for
every push to `main` and `rust-rewrite`, every pull request and on demand. A tag matching `v*.*.*`
additionally creates a draft GitHub release with the installer
`AirPodsDesktop-<version>-x64-setup.exe` and the `CHANGELOG.md` section as its notes. Test the draft
before publishing it by hand.

## Prepare a release

You need GNU make and Git for Windows' bash on `PATH`, plus the build tools from `README.md`.
`make` alone lists the targets.

1. Describe the changes under `## [Unreleased]` in `CHANGELOG.md` and merge them.
2. Check the version the release gets: `make next-version`. It is the last tag plus one patch
   (`BUMP=minor` or `BUMP=major`, or `VERSION=v1.2.3`). A version raised by hand in `Cargo.toml`
   and not released yet is used as it is.
3. Run `make release`. It refuses a dirty tree or an existing tag, runs `make check`, writes the
   version into `Cargo.toml`, `package.json`, `src-tauri/tauri.conf.json` and their lock files,
   turns `[Unreleased]` into the release section, commits `chore: release vX.Y.Z`, tags it and pushes
   branch and tag atomically.
4. When the workflow is done, test the installer from the draft, then publish the draft on GitHub.
   `make publish` puts the `CHANGELOG.md` section into the release again if it was edited.

`scripts/release-version.sh` does the version work: `next`, `set`, `check` and `notes`. The workflow
rejects a tag whose version differs from any of the three version files.

## Verify a release

- Install over the previous release while it runs in the tray: the installer must offer to close it.
- Start the app once with a version 0.7 still installed: the binding and the settings are taken over.
- Open the case: the popup appears without taking the focus.
- Take a pod out while media plays: playback pauses, and resumes when the pod is back.

## Code signing

The installer is not signed. Windows SmartScreen warns until the release has a reputation or a
signing certificate is configured (`bundle.windows.certificateThumbprint` or `signCommand` in
`src-tauri/tauri.conf.json`, with the certificate from a secret store, never from the repository).
