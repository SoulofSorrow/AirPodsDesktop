import { describe, expect, it } from "vitest";

import { centredUnder, mediaWidth, stillLayout, VIEW, WINDOW } from "../layout";

describe("layout", () => {
  it("composes the still row like the iOS sheet", () => {
    const layout = stillLayout({ width: 100, height: 300 }, { width: 100, height: 300 }, { width: 200, height: 392 });
    expect(layout.width).toBe(100 + 78 + 100 + 78 + 200);
    expect(layout.leftCenter).toBeCloseTo(50 / 556);
    expect(layout.rightCenter).toBeCloseTo((178 + 50) / 556);
    expect(layout.caseCenter).toBeCloseTo((356 + 100) / 556);
    expect(layout.parts[2]?.top).toBe(0);
    expect(layout.parts[0]?.top).toBeCloseTo(46 / 392);
  });

  it("fits wide pictures into the view", () => {
    expect(mediaWidth(2)).toBe(220);
    expect(mediaWidth(4)).toBe(VIEW.width);
    expect(mediaWidth(320 / 432)).toBe(81);
  });

  it("centres rings under objects and keeps them in the window", () => {
    const media = mediaWidth(2);
    expect(centredUnder(0.5, 72, media)).toBe(Math.round(WINDOW.width / 2 - 36));
    expect(centredUnder(0, 300, media)).toBe(0);
    expect(centredUnder(1, 300, media)).toBe(WINDOW.width - 300);
  });
});
