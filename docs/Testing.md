# Manual Tests and Merge Order

What to test by hand before and after each merge of the Rust rewrite, and in which order to merge.
The automated checks (`make check`, the Windows workflow) cover the platform-independent logic;
everything that touches Bluetooth, audio, the taskbar or Windows notifications is only
compile-checked and must be tested here.

## Branches and pull requests

| Branch | Pull request | Base | Content |
| --- | --- | --- | --- |
| `rust-rewrite` | none yet | `main` | The rewrite: core, popup, tray, settings, ear detection, lid popup, update check |
| `feat/remaining-features` | #3 | `rust-rewrite` | Quick Connect, automatic connection on playback, low audio latency, taskbar battery |
| `feat/proposed-features` | #4 | `feat/remaining-features` | One-AirPod ear detection, resume limit, low battery warning, switching AirPods, device list |
| `docs/test-merge-guide` | #5 | `rust-rewrite` | This document |

`main` still holds version 0.7.1 (Qt). Nothing reaches users before a release is published.

## Merge order

```text
#5 docs ───────────────┐
                       v
#4 ──> #3 ──> rust-rewrite ──> main ──> tag v0.8.0 ──> draft release ──> publish
```

| Step | Before the merge | Merge | After the merge |
| --- | --- | --- | --- |
| 0 | Nothing (documentation only) | #5 into `rust-rewrite` | Nothing |
| 1 | Phase A on the `rust-rewrite` build, then phase B on the #3 build | #3 into `rust-rewrite` | Smoke test S on the `rust-rewrite` build; change the base of #4 to `rust-rewrite` |
| 2 | Phase C on the #4 build | #4 into `rust-rewrite` | Smoke test S on the `rust-rewrite` build |
| 3 | Open a pull request `rust-rewrite` -> `main`; full run (phases A, B, C) on its build, Windows 10 and 11 | Into `main` | Smoke test S on the `main` build |
| 4 | `make release VERSION=v0.8.0` on `main` | Tag | Phase R on the installer of the draft release, then publish |

Rules:

- **Use "Create a merge commit"** (or "Rebase and merge") for #3. A squash merge gives
  `rust-rewrite` new commits that #4 does not contain, and #4 then conflicts. If you deleted
  `feat/remaining-features` after merging #3, GitHub moves #4 to `rust-rewrite` by itself;
  otherwise change the base in #4 with "Edit".
- Merge only when the Windows workflow of the pull request is green.
- A failed test blocks the merge of the branch that introduced the feature. Write the test id and
  the log lines into the pull request.

## Preparation

| What | Why |
| --- | --- |
| Windows 11 PC, ideally also Windows 10 | Taskbar code differs between them |
| AirPods with case (any supported model), charged and partly discharged | Batteries, lid, ears, low battery |
| A second pair of Bluetooth headphones, or second AirPods | Quick Connect with other devices, switching AirPods |
| Version 0.7.1 installed with bound AirPods, on at least one test run | Migration of binding and settings |
| Two apps that play audio, e.g. a browser with a video and Spotify | Ear detection pauses all sessions |

### Getting a build

1. Open the pull request, tab "Checks", run "Windows", section "Artifacts".
2. Download `AirPodsDesktop-<version>-<sha>`, unzip, run `AirPodsDesktop-<version>-x64-setup.exe`.
3. For a branch without a pull request (`rust-rewrite`, `main`): tab "Actions", workflow "Windows",
   the latest run of that branch.

Installing a newer build over an older one keeps the settings.

### Useful paths

| Path | Content |
| --- | --- |
| `%APPDATA%\com.soulofsorrow.airpodsdesktop\settings.json` | Settings; delete to test a first start |
| `%LOCALAPPDATA%\com.soulofsorrow.airpodsdesktop\logs\AirPodsDesktop.log` | Log; Settings > Device > "Open logs directory" |
| `HKCU\Software\AirPodsDesktop\AirPodsDesktop` | Settings of version 0.7 (read once at the first start) |
| `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, value `AirPodsDesktop` | Autostart |

Restart Explorer: `taskkill /f /im explorer.exe && start explorer.exe` in a command prompt.

## Phase A: rewrite (`rust-rewrite`)

| Id | Steps | Expected |
| --- | --- | --- |
| A1 | Delete `settings.json`, no version 0.7 installed. Install and start. | Installer needs no administrator rights. Tray icon appears. Popup opens with "Bind to AirPods". |
| A2 | Version 0.7.1 installed and bound. Install 0.8 and start it. Then quit 0.7 and uninstall it. Restart Windows. | 0.8 shows the bound AirPods without binding again. Language, ear detection, lid popup, range and tray battery match 0.7. After the restart 0.8 starts (if autostart was on) and 0.7 is gone. |
| A3 | Settings > Device: bind the AirPods, unbind, bind again. | Paired AirPods are listed with model and connection dot. Unbinding shows "Waiting for Binding" in the popup and the tooltip. |
| A4 | Click the tray icon, wait 10 s; open again and hover; press Esc; open again and click elsewhere. | Opens bottom right on the monitor with the cursor. Hides after 10 s, not while hovered, on Esc and on focus loss. |
| A5 | Type in Notepad. Open the case next to the PC. Keep typing. Close the case. | Popup slides in without taking the focus (typing continues in Notepad). Closing the case hides it. |
| A6 | Compare the popup with an iPhone: both pods in the case, one pod out, both out, case charging, one pod at 20% or less. | Same percentages; charging bolt on charging parts; red ring at 20% or less; separate pictures when one pod is out. |
| A7 | Play a video in a browser and music in Spotify. Take one pod out, put it back. | Both pause; both resume. Turn ear detection off: nothing happens. |
| A8 | Hover the tray icon. Set "Display battery on tray icon" to "Always" and "When low". | Tooltip shows name, left, right, case. Icon shows the emptier pod as a number; "When low" only at 20% or less. |
| A9 | Change language, appearance (light, dark, system), autostart, range slider. | Settings window, popup and tray menu switch language at once. Theme follows Windows in "System". Autostart appears in Task Manager > Startup apps. |
| A10 | Turn Bluetooth off in Windows, wait, turn it on. | Popup shows "Unavailable"; within about 5 s after turning on, batteries come back. Binding stays. |
| A11 | Put the PC to sleep with the AirPods connected, wake it. | Batteries come back without restarting the app. |
| A12 | Start the app a second time from the start menu. | No second tray icon; the popup of the running app opens. |
| A13 | Settings > About: "Check for updates", with and without pre-releases. | No error; offers only versions newer than the installed one. |
| A14 | Use the app for an hour in a room with other AirPods. Open the log. | Log stays small (no line per foreign advertisement). |
| A15 | Restart Explorer. | Tray icon comes back. |
| A16 | Install the same build again while the app runs. | Installer offers to close the running app; afterwards it starts again. |

## Phase B: Quick Connect, low audio latency, taskbar battery (#3)

Run A4, A5 and A7 again as a smoke test first.

| Id | Steps | Expected |
| --- | --- | --- |
| B1 | Settings > Features: turn on quick connect, choose the headphones. Disconnect them in Windows Bluetooth settings. Click the tray icon. | Popup shows "Connecting to ..." with a spinner, then the batteries. Windows shows the headphones connected. |
| B2 | Headphones connected, click the tray icon. | Popup with batteries opens immediately, no notice. |
| B3 | Headphones off. Click the tray icon. | Notice in red: device not available. No hanging spinner. |
| B4 | Headphones on but out of range. Click; wait 10 s. | "Connecting ..." then "timed out" or "could not connect". |
| B5 | Turn on "Connect automatically when audio starts playing". Disconnect the headphones. Start a video. | Headphones connect; the popup opens. No notice while they were connected already. |
| B6 | Headphones off, automatic connection on. Start a video: failure notice. Stop and start the video within 30 s, then again after 30 s. | One notice, no second attempt within 30 s, a new attempt after 30 s. |
| B7 | B1 with headphones that are not AirPods. | Works the same. |
| B8 | Turn on low audio latency, connect the AirPods. Open the log and the Windows volume mixer. | Log: "Low audio latency: silent stream open on <AirPods output>". The mixer shows AirPodsDesktop on the AirPods output only, never on the speakers. Short sounds (a Windows notification sound) play completely. |
| B9 | B8, then disconnect the AirPods; then turn the setting off. | Log: silent stream closed; nothing plays on the speakers. |
| B10 | Low audio latency and automatic connection on together, no other audio. | The silent stream does not trigger automatic connection. |
| B11 | Settings > General: "Display battery on taskbar" "As text", then "As icon", light and dark taskbar. | Display left of the notification area, task buttons do not overlap it, readable in both themes; disappears when the AirPods disconnect. |
| B12 | B11, then restart Explorer; then "Disable"; then quit the app. | Display returns within a few seconds; disabling and quitting give the task buttons their room back. |
| B13 | Click the taskbar display left and right. | Left toggles the popup, right opens the settings. |
| B14 | B11 with the taskbar on the left side (Windows 10) and at 150% scaling. | Display fits, text not cut off. |
| B15 | B11 on Windows 11. | Write down whether the display appears. Known risk: it may be hidden behind the Windows 11 taskbar. |
| B16 | A2 with quick connect, automatic connection, low audio latency and taskbar battery set in 0.7. | All four are taken over. |

## Phase C: proposed features (#4)

Run A4, A5, A7 and B1 again as a smoke test first.

| Id | Steps | Expected |
| --- | --- | --- |
| C1 | Ear detection "Both AirPods" (default). Repeat A7. | As before. |
| C2 | "One AirPod". Wear only the left pod while playing; take it out; put it in. Then wear both, take one out, then the other. | Single pod: pauses and resumes. Two pods: keeps playing when one comes out, pauses when the last comes out. |
| C3 | Change the mode while wearing the AirPods. | No pause or resume caused by the switch. |
| C4 | Resume "Within 5 minutes". Pause by taking the pods out; put them in after 1 minute; again after 6 minutes. "Always": after 6 minutes. | Resumes after 1 minute, not after 6; with "Always" it resumes. |
| C5 | Low battery warning on, one pod or the case at 20% or less and not charging (a partly used pair, or wait). | One Windows notification "Low battery" with the device and the part. No second one until it charged. Turned off: none. Focus assist may hold it back. |
| C6 | Bind AirPods A, then AirPods B (Settings > Device). Open the tray menu. Switch to A. Forget B. | Both listed under "Your AirPods", current one marked "In use". Tray menu "Switch AirPods" with both; switching binds A and shows its batteries. Forgetting removes B without unbinding. |
| C7 | After A2 (binding from 0.7), connect the AirPods once. | "Your AirPods" shows their name instead of an address. |
| C8 | Languages other than English and German. | New texts appear in English; nothing is empty. |
| C9 | README on GitHub, branch `feat/proposed-features`. | "Supported devices" lists the models. |

## Smoke test S (after each merge)

On the build of the target branch: A1 (or install over the previous build), A4, A5, A7, plus the
first test of each feature merged so far (B1, B8, B11, C2, C6). Fifteen minutes.

## Phase R: release

1. On `main`: `make release VERSION=v0.8.0`. The workflow builds the installer and creates a draft
   release.
2. Download the installer from the draft. Run A1, A2 and the smoke test S with it.
3. Mark the release as **pre-release** first. Version 0.7 offers no pre-releases unless the user
   turned them on, so only testers get 0.8.0 until you remove the flag.
4. After a few days without problems: remove the pre-release flag.

## When something breaks

- Before a merge: fix on the feature branch; the pull request updates by itself.
- After a merge into `rust-rewrite` or `main`, before a release: revert the merge commit
  (`git revert -m 1 <merge commit>`) or fix forward; users are not affected.
- After publishing: release a fixed 0.8.1; 0.7 users are only affected once the pre-release flag is
  removed.

## Checklist

```text
[ ] #5 merged
[ ] Phase A on rust-rewrite                 Windows 11 [ ]  Windows 10 [ ]
[ ] Phase B on #3                           Windows 11 [ ]  Windows 10 [ ]
[ ] #3 merged (merge commit), smoke test S
[ ] #4 base changed to rust-rewrite, CI green
[ ] Phase C on #4
[ ] #4 merged, smoke test S
[ ] PR rust-rewrite -> main, full run A, B, C, CI green
[ ] Merged into main, smoke test S
[ ] make release VERSION=v0.8.0, phase R on the draft installer
[ ] Published as pre-release
[ ] Pre-release flag removed
```
