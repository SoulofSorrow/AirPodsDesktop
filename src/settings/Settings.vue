<script setup lang="ts">
import { openUrl } from "@tauri-apps/plugin-opener";
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";

import { api, events } from "../api";
import { nativeName, setLocale } from "../i18n";
import { setAppearance } from "../theme";
import BatteryChart from "../components/BatteryChart.vue";
import ShortcutInput from "../components/ShortcutInput.vue";
import type { AppInfo, AudioDevice, BatteryHistory, KnownDevice, PairedDevice, Settings, UpdateInfo } from "../types";

const { t } = useI18n();

const settings = ref<Settings | null>(null);
const info = ref<AppInfo | null>(null);
const devices = ref<PairedDevice[]>([]);
const loadingDevices = ref(false);
const audioDevices = ref<AudioDevice[]>([]);
const update = ref<UpdateInfo | null>(null);
const error = ref<string | null>(null);
const section = ref("general");
const unlisten: (() => void)[] = [];

const sections = ["general", "features", "battery", "device", "about"] as const;
const sectionTitles: Record<(typeof sections)[number], string> = {
  general: "settings.general",
  features: "settings.features",
  device: "settings.device",
  about: "settings.about",
  battery: "settings.battery",
};

const bound = computed(() => (settings.value?.deviceAddress ?? 0) !== 0);

function describe(failure: unknown): string {
  return failure instanceof Error ? failure.message : String(failure);
}

async function run<T>(action: () => Promise<T>): Promise<T | undefined> {
  error.value = null;
  try {
    return await action();
  } catch (failure) {
    error.value = describe(failure);
    console.error(failure);
    return undefined;
  }
}

async function adopt(next: Settings | undefined): Promise<void> {
  if (!next) {
    return;
  }
  settings.value = next;
  setAppearance(next.appearanceMode);
  info.value = (await run(api.appInfo)) ?? info.value;
  if (info.value) {
    await setLocale(info.value.locale);
  }
}

async function change<K extends keyof Settings>(key: K, value: Settings[K]): Promise<void> {
  if (!settings.value) {
    return;
  }
  await adopt(await run(() => api.saveSettings({ ...settings.value!, [key]: value })));
}

async function refreshDevices(): Promise<void> {
  loadingDevices.value = true;
  devices.value = (await run(api.pairedDevices)) ?? [];
  loadingDevices.value = false;
}

async function refreshAudioDevices(): Promise<void> {
  audioDevices.value = (await run(api.audioDevices)) ?? [];
}

/** The saved quick connect device stays selectable while it is out of range. */
const savedDeviceMissing = computed(
  () =>
    !!settings.value?.quickConnectDevice &&
    !audioDevices.value.some((device) => device.id.toLowerCase() === settings.value?.quickConnectDevice.toLowerCase()),
);

async function bind(device: PairedDevice): Promise<void> {
  await adopt(await run(() => api.bind(device.address, device.name)));
}

async function switchTo(device: KnownDevice): Promise<void> {
  await adopt(await run(() => api.bind(device.address)));
}

async function forget(device: KnownDevice): Promise<void> {
  await adopt(await run(() => api.forget(device.address)));
}

/** Bluetooth address as the 12 hex digits Windows shows, for AirPods without a known name. */
function deviceLabel(device: KnownDevice): string {
  return device.name || device.address.toString(16).toUpperCase().padStart(12, "0");
}

const resumeChoices = [0, 5, 15, 30, 60, 120];

async function unbind(): Promise<void> {
  await adopt(await run(api.unbind));
  await refreshDevices();
}

async function restoreDefaults(): Promise<void> {
  await adopt(await run(api.restoreDefaults));
}

async function checkUpdate(): Promise<void> {
  update.value = (await run(api.checkUpdate)) ?? null;
}

async function skipUpdate(): Promise<void> {
  if (update.value) {
    const version = update.value.version;
    await run(() => api.skipUpdate(version));
    update.value = null;
  }
}

function open(url: string): void {
  openUrl(url).catch((failure: unknown) => (error.value = describe(failure)));
}

const history = ref<BatteryHistory | null>(null);
const historyNow = ref(Date.now() / 1000);
let historyTimer: number | undefined;

async function refreshHistory(): Promise<void> {
  history.value = (await run(api.batteryHistory)) ?? null;
  historyNow.value = Date.now() / 1000;
}

/** "2 h 15 min" or "45 min". */
function duration(minutes: number): string {
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return hours > 0 ? `${hours} h ${rest} min` : `${rest} min`;
}

function show(name: string): void {
  section.value = sections.includes(name as (typeof sections)[number]) ? name : "general";
  window.clearInterval(historyTimer);
  if (section.value === "device") {
    void refreshDevices();
  } else if (section.value === "features") {
    void refreshAudioDevices();
  } else if (section.value === "battery") {
    void refreshHistory();
    historyTimer = window.setInterval(() => void refreshHistory(), 60_000);
  }
}

onMounted(async () => {
  unlisten.push(
    await events.settingsChanged((next) => void adopt(next)),
    await events.settingsSection(show),
    await events.update((next) => (update.value = next)),
  );
  await adopt(await run(api.settings));
  if (!settings.value) {
    // Keep the error on screen: without settings there is nothing else to show.
    return;
  }
  update.value = (await run(api.update)) ?? null;
  show((window as { __APD_SECTION__?: string }).__APD_SECTION__ ?? "general");
});

onBeforeUnmount(() => {
  window.clearInterval(historyTimer);
  unlisten.forEach((stop) => stop());
});
</script>

<template>
  <div v-if="settings && info" class="window">
    <nav class="sidebar">
      <h1>{{ t("settings.title") }}</h1>
      <button
        v-for="name in sections"
        :key="name"
        type="button"
        :class="{ active: section === name }"
        @click="show(name)"
      >
        {{ t(sectionTitles[name]) }}
      </button>
    </nav>

    <main class="content">
      <p v-if="error" class="error" role="alert">{{ error }}</p>

      <div v-if="update" class="banner">
        <div>
          <strong>{{ t("update.newVersion") }} {{ update.version }}</strong>
          <span class="muted">{{ update.prerelease ? t("update.preview") : t("update.stable") }}</span>
        </div>
        <div class="actions">
          <button type="button" class="primary" @click="open(update.url)">{{ t("update.view") }}</button>
          <button type="button" @click="skipUpdate">{{ t("update.skip") }}</button>
        </div>
      </div>

      <section v-if="section === 'general'">
        <h2>{{ t("settings.general") }}</h2>
        <div class="group">
          <label class="row">
            <span>{{ t("settings.language") }}</span>
            <select :value="settings.languageLocale" @change="change('languageLocale', ($event.target as HTMLSelectElement).value)">
              <option value="">{{ t("settings.appearanceSystem") }}</option>
              <option v-for="locale in info.locales" :key="locale" :value="locale">{{ nativeName(locale) }}</option>
            </select>
          </label>
          <label class="row">
            <span>{{ t("settings.appearance") }}</span>
            <select
              :value="settings.appearanceMode"
              @change="change('appearanceMode', ($event.target as HTMLSelectElement).value as Settings['appearanceMode'])"
            >
              <option value="system">{{ t("settings.appearanceSystem") }}</option>
              <option value="light">{{ t("settings.appearanceLight") }}</option>
              <option value="dark">{{ t("settings.appearanceDark") }}</option>
            </select>
          </label>
          <label class="row">
            <span>{{ t("settings.autoRun") }}</span>
            <input type="checkbox" role="switch" :checked="settings.autoRun" @change="change('autoRun', !settings.autoRun)" />
          </label>
          <label class="row">
            <span>{{ t("settings.trayBattery") }}</span>
            <select
              :value="settings.trayIconBattery"
              @change="change('trayIconBattery', ($event.target as HTMLSelectElement).value as Settings['trayIconBattery'])"
            >
              <option value="disable">{{ t("settings.trayBatteryDisable") }}</option>
              <option value="whenLowBattery">{{ t("settings.trayBatteryLow") }}</option>
              <option value="always">{{ t("settings.trayBatteryAlways") }}</option>
            </select>
          </label>
          <label class="row">
            <span>{{ t("settings.taskbarBattery") }}</span>
            <select
              :value="settings.taskbarBattery"
              @change="change('taskbarBattery', ($event.target as HTMLSelectElement).value as Settings['taskbarBattery'])"
            >
              <option value="disable">{{ t("settings.trayBatteryDisable") }}</option>
              <option value="text">{{ t("settings.taskbarBatteryText") }}</option>
              <option value="icon">{{ t("settings.taskbarBatteryIcon") }}</option>
            </select>
          </label>
        </div>

        <h2>{{ t("settings.shortcuts") }}</h2>
        <p class="muted">{{ t("settings.shortcutHint") }}</p>
        <div class="group">
          <div class="row">
            <span>{{ t("settings.shortcutPopup") }}</span>
            <ShortcutInput :model-value="settings.shortcutPopup" @change="change('shortcutPopup', $event)" />
          </div>
          <div class="row">
            <span>{{ t("settings.shortcutConnect") }}</span>
            <ShortcutInput :model-value="settings.shortcutConnect" @change="change('shortcutConnect', $event)" />
          </div>
        </div>
      </section>

      <section v-else-if="section === 'features'">
        <h2>{{ t("settings.features") }}</h2>
        <div class="group">
          <label class="row">
            <span>
              {{ t("settings.earDetection") }}
              <small>{{ t("settings.earDetectionDescription") }}</small>
            </span>
            <input
              type="checkbox"
              role="switch"
              :checked="settings.automaticEarDetection"
              @change="change('automaticEarDetection', !settings.automaticEarDetection)"
            />
          </label>
          <label class="row">
            <span>
              {{ t("settings.earDetectionMode") }}
              <small>{{ t("settings.earDetectionModeDescription") }}</small>
            </span>
            <select
              :value="settings.earDetectionMode"
              :disabled="!settings.automaticEarDetection"
              @change="change('earDetectionMode', ($event.target as HTMLSelectElement).value as Settings['earDetectionMode'])"
            >
              <option value="bothPods">{{ t("settings.earDetectionBoth") }}</option>
              <option value="anyPod">{{ t("settings.earDetectionAny") }}</option>
            </select>
          </label>
          <label class="row">
            <span>
              {{ t("settings.resumeLimit") }}
              <small>{{ t("settings.resumeLimitDescription") }}</small>
            </span>
            <select
              class="wide"
              :value="settings.resumeLimitMinutes"
              :disabled="!settings.automaticEarDetection"
              @change="change('resumeLimitMinutes', Number(($event.target as HTMLSelectElement).value))"
            >
              <option v-for="minutes in resumeChoices" :key="minutes" :value="minutes">
                {{ minutes === 0 ? t("settings.resumeAlways") : t("settings.resumeMinutes", [minutes]) }}
              </option>
            </select>
          </label>
          <label class="row">
            <span>
              {{ t("settings.lidPopup") }}
              <small>{{ t("settings.lidPopupDescription") }}</small>
            </span>
            <input
              type="checkbox"
              role="switch"
              :checked="settings.popupOnLidOpen"
              @change="change('popupOnLidOpen', !settings.popupOnLidOpen)"
            />
          </label>
          <label class="row">
            <span>{{ t("settings.range") }} <small>{{ settings.rssiMin }} dBm</small></span>
            <input
              type="range"
              min="-100"
              max="-50"
              step="1"
              :value="settings.rssiMin"
              @change="change('rssiMin', Number(($event.target as HTMLInputElement).value))"
            />
          </label>
          <label class="row">
            <span>
              {{ t("settings.lowLatency") }}
              <small>{{ t("settings.lowLatencyDescription") }}</small>
            </span>
            <input
              type="checkbox"
              role="switch"
              :checked="settings.lowAudioLatency"
              @change="change('lowAudioLatency', !settings.lowAudioLatency)"
            />
          </label>
          <label class="row">
            <span>
              {{ t("settings.lowBatteryWarning") }}
              <small>{{ t("settings.lowBatteryWarningDescription") }}</small>
            </span>
            <input
              type="checkbox"
              role="switch"
              :checked="settings.lowBatteryWarning"
              @change="change('lowBatteryWarning', !settings.lowBatteryWarning)"
            />
          </label>
          <label class="row">
            <span>
              {{ t("settings.autoSwitchOutput") }}
              <small>{{ t("settings.autoSwitchOutputDescription") }}</small>
            </span>
            <input
              type="checkbox"
              role="switch"
              :checked="settings.autoSwitchOutput"
              @change="change('autoSwitchOutput', !settings.autoSwitchOutput)"
            />
          </label>
          <label class="row">
            <span>
              {{ t("settings.muteMic") }}
              <small>{{ t("settings.muteMicDescription") }}</small>
            </span>
            <input
              type="checkbox"
              role="switch"
              :checked="settings.muteMicWhenRemoved"
              @change="change('muteMicWhenRemoved', !settings.muteMicWhenRemoved)"
            />
          </label>
        </div>

        <h2>{{ t("quickConnect.title") }}</h2>
        <div class="group">
          <label class="row">
            <span>
              {{ t("settings.quickConnect") }}
              <small>{{ t("settings.quickConnectDescription") }}</small>
            </span>
            <input
              type="checkbox"
              role="switch"
              :checked="settings.quickConnect"
              @change="change('quickConnect', !settings.quickConnect)"
            />
          </label>
          <label class="row">
            <span>
              {{ t("settings.quickConnectDevice") }}
              <small>{{ t("settings.quickConnectDeviceDescription") }}</small>
            </span>
            <select
              class="wide"
              :value="settings.quickConnectDevice"
              @change="change('quickConnectDevice', ($event.target as HTMLSelectElement).value)"
            >
              <option value="">-</option>
              <option v-if="savedDeviceMissing" :value="settings.quickConnectDevice">
                {{ t("settings.savedDeviceUnavailable") }}
              </option>
              <option v-for="device in audioDevices" :key="device.id" :value="device.id">{{ device.name }}</option>
            </select>
          </label>
          <label class="row">
            <span>
              {{ t("settings.audioAutoConnect") }}
              <small>{{ t("settings.audioAutoConnectDescription") }}</small>
            </span>
            <input
              type="checkbox"
              role="switch"
              :checked="settings.audioAutoConnect"
              @change="change('audioAutoConnect', !settings.audioAutoConnect)"
            />
          </label>
        </div>
      </section>

      <section v-else-if="section === 'battery'">
        <h2>{{ t("settings.batteryHistory") }}</h2>
        <div class="group padded">
          <BatteryChart v-if="history && history.samples.length > 0" :samples="history.samples" :now="historyNow" />
          <p v-else class="muted">{{ t("settings.batteryEmpty") }}</p>
        </div>
        <p v-if="history?.minutesLeft != null" class="estimate">
          {{ t("settings.batteryLeft", [duration(history.minutesLeft)]) }}
        </p>
        <p v-else-if="history && history.samples.length > 0" class="muted">{{ t("settings.batteryNoEstimate") }}</p>
      </section>

      <section v-else-if="section === 'device'">
        <h2>{{ t("settings.device") }}</h2>
        <div v-if="bound" class="group">
          <div class="row">
            <span>
              {{ t("settings.unbind") }}
              <small>{{ t("settings.unbindDescription") }}</small>
            </span>
            <button type="button" @click="unbind">{{ t("settings.unbind") }}</button>
          </div>
        </div>
        <template v-else>
          <p class="muted">{{ t("bind.select") }}</p>
          <div class="group">
            <p v-if="loadingDevices" class="row muted">...</p>
            <p v-else-if="devices.length === 0" class="row muted">{{ t("bind.noDevice") }}</p>
            <button v-for="device in devices" :key="device.address" type="button" class="row device" @click="bind(device)">
              <span>
                {{ device.name }}
                <small>{{ device.model }}</small>
              </span>
              <span class="dot" :class="{ on: device.connected }" />
            </button>
          </div>
        </template>
        <template v-if="settings.knownDevices.length > 0">
          <h2>{{ t("settings.knownDevices") }}</h2>
          <p class="muted">{{ t("settings.knownDevicesDescription") }}</p>
          <div class="group">
            <div v-for="device in settings.knownDevices" :key="device.address" class="row">
              <span>{{ deviceLabel(device) }}</span>
              <span class="actions">
                <span v-if="device.address === settings.deviceAddress" class="muted">{{ t("settings.currentDevice") }}</span>
                <button v-else type="button" @click="switchTo(device)">{{ t("settings.switchDevice") }}</button>
                <button type="button" @click="forget(device)">{{ t("settings.forgetDevice") }}</button>
              </span>
            </div>
          </div>
        </template>
        <h2>{{ t("settings.diagnostics") }}</h2>
        <div class="group">
          <div class="row">
            <span>
              {{ t("settings.openLogs") }}
              <small>{{ t("settings.logsDescription") }}</small>
            </span>
            <button type="button" @click="run(api.openLogs)">{{ t("settings.openLogs") }}</button>
          </div>
        </div>
      </section>

      <section v-else>
        <h2>AirPodsDesktop {{ info.version }}</h2>
        <div class="group">
          <div class="row">
            <span>{{ t("update.title") }}</span>
            <button type="button" @click="checkUpdate">{{ t("update.title") }}</button>
          </div>
          <label class="row">
            <span>{{ t("update.preview") }}</span>
            <input
              type="checkbox"
              role="switch"
              :checked="settings.includePrereleases"
              @change="change('includePrereleases', !settings.includePrereleases)"
            />
          </label>
          <div class="row">
            <span>GitHub</span>
            <button type="button" class="link" @click="open(info.repository)">{{ info.repository }}</button>
          </div>
          <div class="row">
            <span>{{ t("settings.restoreDefaults") }}</span>
            <button type="button" @click="restoreDefaults">{{ t("settings.restoreDefaults") }}</button>
          </div>
        </div>
        <h2>{{ t("settings.translators") }}</h2>
        <p class="muted">{{ t("settings.translatorNames") }}</p>
        <h2>{{ t("settings.thirdParty") }}</h2>
        <p class="muted">Tauri, Vue, vue-i18n, windows-rs, serde, ureq. GPL-3.0-or-later.</p>
      </section>
    </main>
  </div>
  <div v-else-if="error" class="window failed">
    <p class="error" role="alert">{{ error }}</p>
  </div>
</template>

<style scoped>
.window {
  display: grid;
  grid-template-columns: 200px 1fr;
  height: 100vh;
  background: var(--window-background);
  color: var(--text);
}
.sidebar {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 16px 8px;
}
.sidebar h1 {
  margin: 0 8px 12px;
  font-size: 18px;
}
.sidebar button {
  padding: 8px 12px;
  border: none;
  border-radius: 6px;
  background: none;
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
}
.sidebar button:hover {
  background: var(--surface);
}
.sidebar button.active {
  background: var(--surface);
  font-weight: 600;
}
.content {
  overflow-y: auto;
  padding: 16px 24px 24px;
  user-select: text;
}
h2 {
  margin: 20px 0 8px;
  font-size: 14px;
  font-weight: 600;
}
.group {
  border: 1px solid var(--separator);
  border-radius: 8px;
  background: var(--surface);
  overflow: hidden;
}
.row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  width: 100%;
  min-height: 48px;
  margin: 0;
  padding: 8px 16px;
  border: none;
  border-bottom: 1px solid var(--separator);
  background: none;
  color: inherit;
  font: inherit;
  text-align: left;
}
.row:last-child {
  border-bottom: none;
}
.row small,
.muted {
  display: block;
  color: var(--text-secondary);
  font-size: 12px;
}
button.device {
  cursor: pointer;
}
button.device:hover {
  background: var(--window-background);
}
.dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--control-border);
}
.dot.on {
  background: var(--battery-normal);
}
select,
.row > button,
.actions button {
  min-width: 140px;
  padding: 5px 10px;
  border: 1px solid var(--control-border);
  border-radius: 6px;
  background: var(--window-background);
  color: inherit;
  font: inherit;
  cursor: pointer;
}
.row > button.link {
  border: none;
  background: none;
  color: var(--accent);
  min-width: 0;
}
button.primary {
  border-color: var(--accent);
  background: var(--accent);
  color: #fff;
}
.group.padded {
  padding: 12px 16px;
}
.estimate {
  margin: 10px 0 0;
  font-weight: 600;
}
select.wide {
  flex: none;
  width: 220px;
}
input[type="checkbox"] {
  width: 18px;
  height: 18px;
  accent-color: var(--accent);
}
input[type="range"] {
  width: 200px;
  accent-color: var(--accent);
}
.banner {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 8px;
  padding: 12px 16px;
  border: 1px solid var(--accent);
  border-radius: 8px;
  background: var(--surface);
}
.banner .muted {
  display: inline;
  margin-left: 8px;
}
.actions {
  display: flex;
  align-items: center;
  gap: 8px;
}
.actions button {
  min-width: 0;
}
.window.failed {
  display: block;
  padding: 24px;
}
.error {
  padding: 8px 12px;
  border-radius: 6px;
  background: var(--battery-alarm);
  color: #fff;
}
</style>
