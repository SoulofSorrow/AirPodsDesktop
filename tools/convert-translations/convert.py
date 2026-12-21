"""Converts the Qt Linguist catalogs of the Qt version into the JSON locales of the app.

Usage: python tools/convert-translations/convert.py SOURCE_TRANSLATION_DIR OUTPUT_DIR

Every key below names the Qt context and source text it is taken from. Placeholders `%1`, `%2`
become `{0}`, `{1}`. Strings without a translation are left out, so the English text is used.
"""

from __future__ import annotations

import json
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

KEYS: dict[str, tuple[str, str]] = {
    "status.unavailable": ("QObject", "Unavailable"),
    "status.disconnected": ("QObject", "Disconnected"),
    "status.unbound": ("QObject", "Waiting for Binding"),
    "popup.bind": ("Gui::MainWindow", "Bind to AirPods"),
    "popup.close": ("Gui::SettingsWindow", "Close"),
    "bind.select": ("Gui::MainWindow", "Please select your AirPods device below."),
    "bind.noDevice": (
        "QMessageBox",
        "No paired device found.\nYou need to pair your AirPods in Windows Bluetooth Settings first.",
    ),
    "bind.confirm": ("SelectWindow", "Select"),
    "quickConnect.title": ("Gui::TrayIcon", "Quick connect"),
    "quickConnect.disabled": ("Gui::TrayIcon", "Quick connection is disabled."),
    "quickConnect.noDevice": ("Gui::TrayIcon", "Choose a Bluetooth audio device in Settings first."),
    "quickConnect.unavailable": (
        "Gui::TrayIcon",
        "The selected device is not available. Turn it on or bring it into range.",
    ),
    "quickConnect.connecting": ("Gui::TrayIcon", "Connecting to %1..."),
    "quickConnect.timedOut": ("Gui::TrayIcon", "Connection to %1 timed out."),
    "quickConnect.failed": ("Gui::TrayIcon", "Windows could not connect to %1."),
    "settings.quickConnect": ("SettingsWindow", "Connect the selected device on a tray icon click"),
    "settings.quickConnectDescription": (
        "QObject",
        (
            "Single-click the tray icon to connect the selected device when disconnected, or show battery "
            "information when connected. Battery information opens automatically after a successful connection."
        ),
    ),
    "settings.quickConnectDevice": ("SettingsWindow", "Device"),
    "settings.quickConnectDeviceDescription": (
        "SettingsWindow",
        "The paired Bluetooth audio device a tray icon click connects.",
    ),
    "settings.savedDeviceUnavailable": ("Gui::SettingsWindow", "Saved device (not available)"),
    "settings.audioAutoConnect": ("SettingsWindow", "Connect automatically when audio starts playing"),
    "settings.audioAutoConnectDescription": (
        "QObject",
        (
            "Connect the selected device when audio starts playing and it is disconnected. After a failure, "
            "wait at least 30 seconds and start playback again to retry."
        ),
    ),
    "settings.lowLatency": ("SettingsWindow", "Low audio latency"),
    "settings.lowLatencyDescription": (
        "QObject",
        (
            "Keeps the audio device awake while your AirPods are connected so short sounds start immediately. "
            "This may produce audible hiss and use more battery."
        ),
    ),
    "settings.taskbarBattery": ("SettingsWindow", "Display battery on taskbar"),
    "settings.taskbarBatteryText": ("SettingsWindow", "As text"),
    "settings.taskbarBatteryIcon": ("SettingsWindow", "As icon"),
    "tray.left": ("Gui::TrayIcon", "Left"),
    "tray.right": ("Gui::TrayIcon", "Right"),
    "tray.case": ("Gui::TrayIcon", "Case"),
    "tray.charging": ("Gui::TrayIcon", "charging"),
    "tray.battery": ("Gui::TrayIcon", "Battery"),
    "tray.newVersion": ("Gui::TrayIcon", "New version available!"),
    "tray.settings": ("Gui::TrayIcon", "Settings"),
    "tray.about": ("Gui::TrayIcon", "About"),
    "tray.quit": ("Gui::TrayIcon", "Quit"),
    "welcome.title": ("ApdApplication", "You can find me in the system tray"),
    "welcome.text": (
        "ApdApplication",
        "Click the icon to view battery information, right-click to customize settings or quit.",
    ),
    "settings.title": ("SettingsWindow", "AirPodsDesktop Settings"),
    "settings.general": ("SettingsWindow", "General"),
    "settings.language": ("SettingsWindow", "Language"),
    "settings.appearance": ("SettingsWindow", "Appearance"),
    "settings.appearanceSystem": ("SettingsWindow", "Use system setting"),
    "settings.appearanceLight": ("SettingsWindow", "Light"),
    "settings.appearanceDark": ("SettingsWindow", "Dark"),
    "settings.autoRun": ("SettingsWindow", "Launch when system starts"),
    "settings.features": ("SettingsWindow", "Features"),
    "settings.earDetection": ("SettingsWindow", "Automatic ear detection"),
    "settings.earDetectionDescription": (
        "QObject",
        "It automatically pauses or resumes media when your AirPods are taken out or put in your ears.",
    ),
    "settings.lidPopup": ("SettingsWindow", "Show battery when the case opens"),
    "settings.lidPopupDescription": (
        "QObject",
        (
            "Shows the battery window when you open the case, without taking focus from the app in use. "
            "When off, open it from the tray icon."
        ),
    ),
    "settings.visual": ("SettingsWindow", "Visual"),
    "settings.trayBattery": ("SettingsWindow", "Display battery on tray icon"),
    "settings.trayBatteryDisable": ("SettingsWindow", "Disable"),
    "settings.trayBatteryLow": ("SettingsWindow", "When low battery"),
    "settings.trayBatteryAlways": ("SettingsWindow", "Always"),
    "settings.range": ("SettingsWindow", "Bluetooth maximum receiving range"),
    "settings.device": ("SettingsWindow", "Device"),
    "settings.unbind": ("SettingsWindow", "Unbind AirPods"),
    "settings.unbindDescription": (
        "SettingsWindow",
        "Forget the bound AirPods so that another pair can be bound.",
    ),
    "settings.diagnostics": ("SettingsWindow", "Diagnostics"),
    "settings.openLogs": ("SettingsWindow", "Open logs directory"),
    "settings.logsDescription": ("SettingsWindow", "Log files help when reporting an issue."),
    "settings.about": ("SettingsWindow", "About"),
    "settings.restoreDefaults": ("Gui::SettingsWindow", "Restore Defaults"),
    "settings.thirdParty": ("Gui::SettingsWindow", "Third-Party Libraries:"),
    "settings.translators": ("Gui::SettingsWindow", "Translation Contributors:"),
    "settings.translatorNames": ("Gui::SettingsWindow", "|"),
    "update.title": ("UpdateWindow", "Software Update"),
    "update.view": ("UpdateWindow", "View release"),
    "update.skip": ("UpdateWindow", "Skip this version"),
    "update.later": ("UpdateWindow", "Remind me later"),
    "update.whatsNew": ("UpdateWindow", "What's new"),
    "update.newVersion": ("Gui::UpdateWindow", "New version"),
    "update.preview": ("Gui::UpdateWindow", "Preview release"),
    "update.stable": ("Gui::UpdateWindow", "Stable release"),
    "update.noNotes": ("Gui::UpdateWindow", "No release notes for this version"),
}

PLACEHOLDER = re.compile(r"%(\d)")


def convert_placeholders(text: str) -> str:
    """Turns Qt's `%1` into `{0}`."""
    return PLACEHOLDER.sub(lambda match: "{" + str(int(match.group(1)) - 1) + "}", text)


def read_catalog(path: Path) -> dict[tuple[str, str], str]:
    """Maps (context, source) to the finished translation."""
    translations: dict[tuple[str, str], str] = {}
    for context in ET.parse(path).getroot().iter("context"):
        name = context.findtext("name", default="")
        for message in context.iter("message"):
            translation = message.find("translation")
            if translation is None or translation.get("type") in {"unfinished", "obsolete", "vanished"}:
                continue
            source = message.findtext("source", default="")
            if translation.text:
                translations[(name, source)] = translation.text
    return translations


def write_locale(path: Path, converted: dict[str, str]) -> None:
    """Writes the converted messages and keeps keys added to the JSON file after the conversion."""
    kept: dict[str, str] = {}
    if path.exists():
        try:
            existing = json.loads(path.read_text(encoding="utf-8"))
        except json.JSONDecodeError as error:
            raise SystemExit(f"ERROR: {path} is not valid JSON: {error}") from error
        kept = {key: value for key, value in existing.items() if key not in KEYS and key not in converted}
    path.write_text(json.dumps({**converted, **kept}, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    source_dir, output_dir = Path(sys.argv[1]), Path(sys.argv[2])
    output_dir.mkdir(parents=True, exist_ok=True)

    english = {key: convert_placeholders(source) for key, (_, source) in KEYS.items()}
    english["settings.translatorNames"] = ""
    write_locale(output_dir / "en.json", english)

    catalogs = sorted(source_dir.glob("apd_*.ts"))
    if not catalogs:
        print(f"ERROR: no apd_*.ts files in {source_dir}", file=sys.stderr)
        return 1
    for catalog in catalogs:
        locale = catalog.stem.removeprefix("apd_")
        translations = read_catalog(catalog)
        result = {
            key: convert_placeholders(translations[entry]) for key, entry in KEYS.items() if entry in translations
        }
        write_locale(output_dir / f"{locale}.json", result)
        print(f"{locale}: {len(result)}/{len(KEYS)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
