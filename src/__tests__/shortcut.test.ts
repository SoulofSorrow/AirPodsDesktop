import { describe, expect, it } from "vitest";

import { displayShortcut, shortcutFromEvent } from "../shortcut";

const press = (code: string, modifiers: Partial<Record<"ctrlKey" | "altKey" | "shiftKey" | "metaKey", boolean>> = {}) =>
  shortcutFromEvent({ ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, code, ...modifiers });

describe("shortcut", () => {
  it("builds shortcuts from key presses", () => {
    expect(press("KeyA", { ctrlKey: true, altKey: true })).toBe("Ctrl+Alt+A");
    expect(press("Digit1", { metaKey: true, shiftKey: true })).toBe("Shift+Super+1");
    expect(press("F5", { ctrlKey: true })).toBe("Ctrl+F5");
  });

  it("ignores modifiers alone, Shift alone and other keys", () => {
    expect(press("ControlLeft", { ctrlKey: true })).toBeNull();
    expect(press("KeyA", { shiftKey: true })).toBeNull();
    expect(press("KeyA")).toBeNull();
    expect(press("Enter", { ctrlKey: true })).toBeNull();
  });

  it("shows German names in German", () => {
    expect(displayShortcut("Ctrl+Shift+A", "de_DE")).toBe("Strg+Umschalt+A");
    expect(displayShortcut("Ctrl+Super+A", "en")).toBe("Ctrl+Win+A");
    expect(displayShortcut("", "en")).toBe("");
  });
});
