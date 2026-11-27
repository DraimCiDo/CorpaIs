import { describe, expect, it } from "vitest";
import { lineAt, parseLrc } from "./lyrics";

describe("слова песни", () => {
  const lines = parseLrc("[ar:кто-то]\n[00:10.50] первая\n[01:00.00][00:20] припев\n");
  it("разбирает метки и повторы по порядку", () => {
    expect(lines.map((l) => [l.at, l.text])).toEqual([[10.5, "первая"], [20, "припев"], [60, "припев"]]);
  });
  it("выбирает звучащую строку", () => {
    expect(lineAt(lines, 5)).toBe("");
    expect(lineAt(lines, 15)).toBe("первая");
    expect(lineAt(lines, 61)).toBe("припев");
  });
});
