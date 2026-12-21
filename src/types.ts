// Mirrors the serde types of `apd-core` and the Tauri commands.

export type Status = "unavailable" | "disconnected" | "unbound" | "connected";
export type BatteryBadge = "none" | "left" | "right" | "case";
export type Scene = "podsInCase" | "onePodOut" | "bothPodsOut" | "headset";

export interface BatteryPresentation {
  visible: boolean;
  charging: boolean;
  value: number;
  badge: BatteryBadge;
}

export interface StillPresentation {
  left: string;
  right: string;
  caseBox: string;
}

export interface AnimationPresentation {
  video: string;
  poster: string;
  sourceWidth: number;
  sourceHeight: number;
  podsCenter: number;
  caseCenter: number | null;
  still: StillPresentation | null;
}

export interface Presentation {
  status: Status;
  title: string | null;
  showBindButton: boolean;
  animation: AnimationPresentation | null;
  scene: Scene;
  leftBattery: BatteryPresentation;
  rightBattery: BatteryPresentation;
  caseBattery: BatteryPresentation;
  /** Whether the case lid is open, when both pods are in the case; otherwise unknown. */
  lidOpened: boolean | null;
}

export type AppearanceMode = "system" | "light" | "dark";
export type TrayIconBattery = "disable" | "whenLowBattery" | "always";
export type TaskbarBattery = "disable" | "text" | "icon";
export type EarDetectionMode = "bothPods" | "anyPod";

/** AirPods bound before, offered for switching. */
export interface KnownDevice {
  address: number;
  name: string;
}

export interface Settings {
  languageLocale: string;
  appearanceMode: AppearanceMode;
  autoRun: boolean;
  automaticEarDetection: boolean;
  popupOnLidOpen: boolean;
  rssiMin: number;
  deviceAddress: number;
  trayIconBattery: TrayIconBattery;
  skippedVersion: string;
  includePrereleases: boolean;
  quickConnect: boolean;
  audioAutoConnect: boolean;
  /** Container id `{GUID}` of the device quick connect reconnects. */
  quickConnectDevice: string;
  lowAudioLatency: boolean;
  taskbarBattery: TaskbarBattery;
  earDetectionMode: EarDetectionMode;
  /** 0 means playback always resumes. */
  resumeLimitMinutes: number;
  lowBatteryWarning: boolean;
  /** Most recent first, the bound AirPods included. */
  knownDevices: KnownDevice[];
  /** E.g. "Ctrl+Alt+A"; empty means none. */
  shortcutPopup: string;
  shortcutConnect: string;
  autoSwitchOutput: boolean;
  muteMicWhenRemoved: boolean;
}

/** One minute of battery levels. */
export interface BatterySample {
  /** Seconds since 1970. */
  time: number;
  left: number | null;
  right: number | null;
  case: number | null;
  charging: boolean;
}

export interface BatteryHistory {
  samples: BatterySample[];
  minutesLeft: number | null;
}

/** A paired Bluetooth device with an audio endpoint. */
export interface AudioDevice {
  id: string;
  name: string;
  connected: boolean;
}

/** A quick connect message shown in the popup. */
export interface Notice {
  text: string;
  warning: boolean;
  /** Work is under way; the outcome replaces the notice. */
  busy: boolean;
}

export interface PairedDevice {
  address: number;
  name: string;
  model: string;
  connected: boolean;
}

export interface AppInfo {
  version: string;
  repository: string;
  locale: string;
  locales: string[];
}

export interface UpdateInfo {
  version: string;
  url: string;
  notes: string;
  prerelease: boolean;
}

export interface PopupShow {
  /** True when the user asked for the popup, false when the case was opened. */
  activate: boolean;
}
