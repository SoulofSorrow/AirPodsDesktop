import { mount } from "@vue/test-utils";
import { describe, expect, it } from "vitest";

import BatteryRing from "../components/BatteryRing.vue";

describe("BatteryRing", () => {
  it("shows the level and a side badge", () => {
    const ring = mount(BatteryRing, { props: { battery: { visible: true, charging: false, value: 80, badge: "left" } } });
    expect(ring.text()).toContain("80%");
    expect(ring.text()).toContain("L");
    expect(ring.classes()).not.toContain("low");
    expect(ring.find(".bolt").exists()).toBe(false);
  });

  it("draws low and charging batteries", () => {
    const ring = mount(BatteryRing, { props: { battery: { visible: true, charging: true, value: 20, badge: "case" } } });
    expect(ring.classes()).toContain("low");
    expect(ring.find(".bolt").exists()).toBe(true);
  });

  it("draws no progress at zero", () => {
    const ring = mount(BatteryRing, { props: { battery: { visible: true, charging: false, value: 0, badge: "none" } } });
    expect(ring.find(".level").exists()).toBe(false);
  });
});
