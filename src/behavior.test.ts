import { describe, expect, it, vi } from "vitest";

vi.mock("./bridge", () => ({ call: () => Promise.resolve(null), subscribe: () => () => {} }));

const { canReveal, formatClock, hideReason, isLight } = await import("./behavior");
const { DEFAULTS } = await import("./settings");

const editor = { process: "code.exe", desktop: false, fullscreen: false, covering: true };
const reason = (s: object, front: object = {}, music = false) =>
  hideReason({ ...DEFAULTS, ...s }, { ...editor, ...front }, music);

describe("когда остров прячется", () => {
  it("без настроек остаётся, на весь экран уходит", () => {
    expect(reason({})).toBeNull();
    expect(reason({}, { fullscreen: true })).toBe("fullscreen");
    expect(reason({ hideFullscreen: false }, { fullscreen: true })).toBeNull();
  });
  it("автоскрытие уважает рабочий стол, музыку и положение окна", () => {
    expect(reason({ autoHide: true })).toBe("auto");
    expect(reason({ autoHide: true }, { desktop: true })).toBeNull();
    expect(reason({ autoHide: true, keepOnMusic: true }, {}, true)).toBeNull();
    expect(reason({ autoHide: true, onlyWhenCovering: true }, { covering: false })).toBeNull();
  });
  it("список программ прячет или оставляет", () => {
    expect(reason({ apps: ["code.exe"] })).toBe("app");
    expect(reason({ apps: ["code.exe"], appMode: "keep", autoHide: true }, { fullscreen: true })).toBeNull();
    expect(reason({ apps: ["code.exe"], keepOnMusic: true }, {}, true)).toBe("app");
  });
  it("над полноэкранной программой вызывается только по разрешению", () => {
    expect(canReveal("fullscreen", DEFAULTS)).toBe(false);
    expect(canReveal("fullscreen", { ...DEFAULTS, revealOverFullscreen: true })).toBe(true);
    expect(canReveal("auto", DEFAULTS)).toBe(true);
  });
});

describe("вид", () => {
  it("подбирает цвет текста", () => {
    expect(isLight("#ece4d6")).toBe(true);
    expect(isLight("#16233f")).toBe(false);
  });
  it("форматирует часы", () => {
    const date = new Date(2026, 0, 1, 21, 5, 9);
    expect(formatClock(date, "24", true)).toBe("21:05:09");
    expect(formatClock(date, "12", false)).toMatch(/09:05\s?PM/);
  });
});
