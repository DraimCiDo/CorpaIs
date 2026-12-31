import { describe, expect, it } from "vitest";
import { DAYS, History, barsOf, dateOf, rowsOf, spent, topOf, topRows } from "./history";

const HOUR = 3_600_000;
const days = (...last: History["days"]): History["days"] => [...Array(DAYS - last.length).fill([]), ...last];
const history: History = {
  apps: [{ key: "c:\\a.exe", name: "Игра", path: "c:\\a.exe" }, { key: "c:\\b.exe", name: "Почта", path: "c:\\b.exe" }, { key: "system", name: "System", path: "" }],
  days: days([[0, 5000, 10], [1, 3000, 0]], [[0, 4000, 5], [2, 0, 70]]), today: 20_800, since: 1, processors: 4,
};

describe("история нагрузки", () => {
  it("складывает дни и показывает один", () => {
    const names = (day: number | null, by: "cpu" | "io") => topRows(rowsOf(history, null, day), by, "").map((r) => [r.name, r[by]]);
    expect(names(null, "cpu")).toEqual([["Игра", 9000], ["Почта", 3000]]);
    expect(names(29, "io")).toEqual([["System", 70], ["Игра", 5]]);
    expect(names(3, "cpu")).toEqual([]);
    expect(topRows(rowsOf(history, null, null), "cpu", "поч").map((r) => r.name)).toEqual(["Почта"]);
  });

  it("добавляет сеть своим программам и тем, кого ещё не было", () => {
    const net = { day: null, apps: [{ key: "c:\\a.exe", name: "Игра", bytes: 7 }, { key: "c:\\old.exe", name: "Старая", bytes: 9 }], days: Array(DAYS).fill(1) };
    expect(topRows(rowsOf(history, net, null), "net", "").map((r) => [r.name, r.net, r.cpu])).toEqual([["Старая", 9, 0], ["Игра", 7, 9000]]);
    expect(topRows(rowsOf(history, net, 29), "net", ""), "сеть другого дня сюда не относится").toEqual([]);
    expect(barsOf(history, net, "net", null)).toHaveLength(DAYS);
    expect(barsOf(history, null, "net", null)).toEqual(Array(DAYS).fill(0));
  });

  it("рисует столбики всех программ или одной", () => {
    expect(barsOf(history, null, "cpu", null).slice(-2)).toEqual([8000, 4000]);
    expect(barsOf(history, null, "cpu", "c:\\b.exe").slice(-2)).toEqual([3000, 0]);
  });

  it("меряет сутки 24 часами, а одну программу — мельче", () => {
    const top = (h: number, alone: boolean) => topOf([h * HOUR * 4], "cpu", 4, alone).text;
    expect([top(4, false), top(4, true), top(0.2, true), top(40, false)]).toEqual(["24 ч", "8 ч", "1 ч", "44 ч"]);
    expect(topOf([3e9], "io", 4, false).top).toBeGreaterThan(3e9);
  });

  it("пишет время так, как его понимают", () => {
    expect([100, 4 * 9000, 4 * 60_000, 4 * HOUR].map((ms) => spent(ms, 4))).toEqual(["меньше секунды", "9 с", "1 мин", "1 ч 0 мин"]);
    const last = dateOf(history, DAYS - 1);
    expect([last.getFullYear(), last.getMonth(), last.getDate()]).toEqual([2026, 11, 13]);
  });
});
