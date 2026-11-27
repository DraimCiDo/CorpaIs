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
  it("праздник по датам переходит через Новый год", () => {
    const s = { holiday: "dates" as const, holidayFrom: "12-15", holidayTo: "01-15" };
    expect(holidayNow(s, new Date(2026, 11, 15))).toBe(true);
    expect(holidayNow(s, new Date(2027, 0, 15))).toBe(true);
    expect(holidayNow(s, new Date(2026, 10, 27))).toBe(false);
    expect(holidayNow({ ...s, holiday: "off" }, new Date(2026, 11, 20))).toBe(false);
    expect(holidayNow({ ...s, holidayFrom: "03-01", holidayTo: "03-10" }, new Date(2026, 2, 5))).toBe(true);
  });
});
