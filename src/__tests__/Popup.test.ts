import { flushPromises, mount } from "@vue/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { i18n } from "../i18n";
import type { Notice, PopupShow, Presentation } from "../types";

const handlers: { show?: (show: PopupShow) => void; hide?: () => void; notice?: (notice: Notice) => void } = {};
const hidePopup = vi.fn(async () => undefined);

const presentation: Presentation = {
  status: "unbound",
  title: null,
  showBindButton: true,
  animation: null,
  scene: "podsInCase",
  leftBattery: { visible: false, charging: false, value: 0, badge: "left" },
  rightBattery: { visible: false, charging: false, value: 0, badge: "right" },
  caseBattery: { visible: false, charging: false, value: 0, badge: "case" },
  lidOpened: null,
};

vi.mock("../api", () => ({
  api: { presentation: async () => presentation, hidePopup: () => hidePopup(), openSettings: vi.fn() },
  events: {
    presentation: async () => () => undefined,
    popupShow: async (handler: (show: PopupShow) => void) => {
      handlers.show = handler;
      return () => undefined;
    },
    popupHide: async (handler: () => void) => {
      handlers.hide = handler;
      return () => undefined;
    },
    notice: async (handler: (notice: Notice) => void) => {
      handlers.notice = handler;
      return () => undefined;
    },
  },
}));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ isVisible: async () => false }) }));

const { default: Popup } = await import("../popup/Popup.vue");

describe("Popup", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    hidePopup.mockClear();
  });
  afterEach(() => vi.useRealTimers());

  async function mounted() {
    const popup = mount(Popup, { global: { plugins: [i18n] } });
    await flushPromises();
    return popup;
  }

  it("hides itself after ten seconds", async () => {
    const popup = await mounted();
    handlers.show?.({ activate: true });
    await flushPromises();
    expect(popup.find(".sheet").classes()).toContain("shown");
    vi.advanceTimersByTime(10_000);
    vi.advanceTimersByTime(250);
    expect(hidePopup).toHaveBeenCalledTimes(1);
  });

  it("stays when shown again while sliding out", async () => {
    await mounted();
    handlers.show?.({ activate: true });
    handlers.hide?.();
    vi.advanceTimersByTime(100);
    handlers.show?.({ activate: false });
    vi.advanceTimersByTime(300);
    expect(hidePopup).not.toHaveBeenCalled();
  });

  it("is held while hovered", async () => {
    const popup = await mounted();
    handlers.show?.({ activate: true });
    await popup.find(".sheet").trigger("mouseenter");
    vi.advanceTimersByTime(60_000);
    expect(hidePopup).not.toHaveBeenCalled();
    await popup.find(".sheet").trigger("mouseleave");
    vi.advanceTimersByTime(10_250);
    expect(hidePopup).toHaveBeenCalledTimes(1);
  });

  it("shows quick connect notices until the batteries are shown", async () => {
    const popup = await mounted();
    handlers.show?.({ activate: false });
    handlers.notice?.({ text: "Connecting to AirPods...", warning: false, busy: true });
    await flushPromises();
    expect(popup.find(".notice").text()).toBe("Connecting to AirPods...");
    expect(popup.find(".spinner").exists()).toBe(true);
    handlers.notice?.({ text: "Connection to AirPods timed out.", warning: true, busy: false });
    await flushPromises();
    expect(popup.find(".notice").classes()).toContain("warning");
    handlers.show?.({ activate: true });
    await flushPromises();
    vi.advanceTimersByTime(300);
    await flushPromises();
    expect(popup.find(".notice").exists()).toBe(false);
  });

  it("hides a window that is shown without its sheet", async () => {
    await mounted();
    handlers.hide?.();
    expect(hidePopup).toHaveBeenCalledTimes(1);
  });
});
