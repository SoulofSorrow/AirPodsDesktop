import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { AppInfo, AudioDevice, BatteryHistory, Notice, PairedDevice, PopupShow, Presentation, Settings, UpdateInfo } from "./types";

export const api = {
  presentation: (): Promise<Presentation> => invoke("get_presentation"),
  hidePopup: (): Promise<void> => invoke("hide_popup"),
  openSettings: (section?: string): Promise<void> => invoke("open_settings", { section: section ?? null }),
  settings: (): Promise<Settings> => invoke("get_settings"),
  saveSettings: (settings: Settings): Promise<Settings> => invoke("save_settings", { settings }),
  restoreDefaults: (): Promise<Settings> => invoke("restore_defaults"),
  pairedDevices: (): Promise<PairedDevice[]> => invoke("list_paired_devices"),
  audioDevices: (): Promise<AudioDevice[]> => invoke("list_audio_devices"),
  batteryHistory: (): Promise<BatteryHistory> => invoke("get_battery_history"),
  bind: (address: number, name = ""): Promise<Settings> => invoke("bind_device", { address, name }),
  forget: (address: number): Promise<Settings> => invoke("forget_device", { address }),
  unbind: (): Promise<Settings> => invoke("unbind_device"),
  openLogs: (): Promise<void> => invoke("open_logs"),
  appInfo: (): Promise<AppInfo> => invoke("app_info"),
  update: (): Promise<UpdateInfo | null> => invoke("get_update"),
  checkUpdate: (): Promise<UpdateInfo | null> => invoke("check_update"),
  skipUpdate: (version: string): Promise<void> => invoke("skip_update", { version }),
};

export const events = {
  presentation: (handler: (presentation: Presentation) => void): Promise<UnlistenFn> =>
    listen<Presentation>("presentation", (event) => handler(event.payload)),
  popupShow: (handler: (show: PopupShow) => void): Promise<UnlistenFn> =>
    listen<PopupShow>("popup-show", (event) => handler(event.payload)),
  popupHide: (handler: () => void): Promise<UnlistenFn> => listen("popup-hide", () => handler()),
  notice: (handler: (notice: Notice) => void): Promise<UnlistenFn> =>
    listen<Notice>("notice", (event) => handler(event.payload)),
  settingsChanged: (handler: (settings: Settings) => void): Promise<UnlistenFn> =>
    listen<Settings>("settings-changed", (event) => handler(event.payload)),
  settingsSection: (handler: (section: string) => void): Promise<UnlistenFn> =>
    listen<string>("settings-section", (event) => handler(event.payload)),
  update: (handler: (update: UpdateInfo | null) => void): Promise<UnlistenFn> =>
    listen<UpdateInfo | null>("update", (event) => handler(event.payload)),
};
