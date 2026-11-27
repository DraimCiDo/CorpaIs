import { describe, expect, it } from "vitest";
import { bytes, hex, rgb } from "./format";

describe("форматирование", () => {
  it("размеры", () => {
    expect(bytes(500)).toBe("500 Б");
    expect(bytes(1_887_437)).toBe("1,8 МБ");
    expect(bytes(150 * 1024 * 1024)).toBe("150 МБ");
  });
  it("цвета", () => {
    expect(hex(217, 119, 87)).toBe("#D97757");
    expect(rgb("#D97757")).toBe("rgb(217, 119, 87)");
  });
});
