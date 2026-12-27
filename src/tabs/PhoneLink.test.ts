import { describe, expect, it, vi } from "vitest";

vi.mock("../bridge", () => ({ inTauri: false, call: () => Promise.resolve(null), subscribe: () => () => {} }));

const { ago, dialable } = await import("./PhoneLink");

describe("телефон", () => {
  it("набирает только номера", () => {
    expect(dialable("+7 (900) 000-00-00")).toBe("+79000000000");
    expect(dialable("112")).toBe("112");
    expect(dialable("мама")).toBeNull();
    expect(dialable("1&calc")).toBeNull();
  });
  it("говорит, как давно пришло уведомление", () => {
    expect(ago(0, 30_000)).toBe("сейчас");
    expect(ago(0, 5 * 60_000)).toBe("5 мин");
    expect(ago(0, 3 * 3_600_000)).toBe("3 ч");
  });
});
