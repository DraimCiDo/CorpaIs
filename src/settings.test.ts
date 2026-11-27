import { describe, expect, it, vi } from "vitest";

vi.mock("./bridge", () => ({ call: () => Promise.resolve(null), subscribe: () => () => {} }));

const { holidayNow, hotkeyFrom } = await import("./settings");

const press = (code: string, mods: Partial<Record<"ctrlKey" | "altKey" | "shiftKey" | "metaKey", boolean>> = {}) =>
  hotkeyFrom({ code, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...mods });

describe("настройки", () => {
  it("записывает сочетание независимо от раскладки", () => {
    expect(press("KeyI", { ctrlKey: true, altKey: true })).toBe("ctrl+alt+i");
    expect(press("Space", { altKey: true })).toBe("alt+space");
    expect(press("F9")).toBe("f9");
  });
  it("не принимает одиночные буквы и модификаторы", () => {
    expect(press("KeyA")).toBeNull();
    expect(press("KeyA", { shiftKey: true })).toBeNull();
    expect(press("ControlLeft", { ctrlKey: true })).toBeNull();
  });
  it("зимой включает праздник только в декабре и январе", () => {
    expect(holidayNow("winter", new Date(2026, 11, 1))).toBe(true);
    expect(holidayNow("winter", new Date(2026, 10, 27))).toBe(false);
    expect(holidayNow("off", new Date(2026, 11, 1))).toBe(false);
  });
});
