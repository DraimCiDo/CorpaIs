import { describe, expect, it } from "vitest";
import { bestEntry, cleanTitle, indexAt, parseLrc } from "./lyrics";

describe("слова песни", () => {
  const lines = parseLrc("[ar:кто-то]\n[00:10.50] первая\n[01:00.00][00:20] припев\n");
  it("разбирает метки и повторы по порядку", () => {
    expect(lines.map((l) => [l.at, l.text])).toEqual([[10.5, "первая"], [20, "припев"], [60, "припев"]]);
  });
  it("выбирает звучащую строку", () => {
    expect(indexAt(lines, 5)).toBe(-1);
    expect(lines[indexAt(lines, 15)].text).toBe("первая");
    expect(lines[indexAt(lines, 61)].text).toBe("припев");
    expect([indexAt(lines, 0), indexAt(lines, 20), indexAt(lines, 999)]).toEqual([-1, 1, 2]);
  });
  it("убирает из названия то, чего нет в базе", () => {
    expect(cleanTitle("Song (feat. Someone) [Official Video]")).toBe("Song");
    expect(cleanTitle("Here Comes The Sun - Remastered 2009")).toBe("Here Comes The Sun");
    expect(cleanTitle("Love (Is All)")).toBe("Love (Is All)");
    expect(cleanTitle("(Live)")).toBe("(Live)");
  });
  it("берёт запись той же длины и только со временем строк", () => {
    const found = [
      { syncedLyrics: null, duration: 200 },
      { syncedLyrics: "а", duration: 260 },
      { syncedLyrics: "б", duration: 203 },
      { syncedLyrics: "в", duration: 201 },
    ];
    expect(bestEntry(found, 200)?.syncedLyrics).toBe("в");
    expect(bestEntry(found, 100)).toBeNull();
  });
});
