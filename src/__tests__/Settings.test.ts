import { flushPromises, mount } from "@vue/test-utils";
import { describe, expect, it, vi } from "vitest";

import { i18n } from "../i18n";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("../api", () => ({
  api: {
    settings: async () => {
      throw new Error("get_settings failed");
    },
    appInfo: async () => ({ version: "0.8.0", repository: "x", locale: "en", locales: ["en"] }),
    update: async () => null,
    pairedDevices: async () => [],
  },
  events: {
    settingsChanged: async () => () => undefined,
    settingsSection: async () => () => undefined,
    update: async () => () => undefined,
  },
}));

const { default: Settings } = await import("../settings/Settings.vue");

describe("Settings", () => {
  it("shows the error instead of a blank window when loading fails", async () => {
    const settings = mount(Settings, { global: { plugins: [i18n] } });
    await flushPromises();
    expect(settings.find(".window.failed").exists()).toBe(true);
    expect(settings.text()).toContain("get_settings failed");
  });
});
