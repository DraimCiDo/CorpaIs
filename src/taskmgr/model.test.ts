import { setLanguage } from "../i18n";
import { describe, expect, it } from "vitest";
import { linePath } from "./Graph";
import { App, Proc, ceiling, coresOf, duration, family, fromTasks, groupApps, heat, maskOf, percent, pickApps, sortBy, treeOf, wallTime } from "./model";

const proc = (pid: number, parent: number | null = null, cpu = 0): Proc => ({
  id: `${pid}:1`, pid, parent: parent === null ? null : `${parent}:1`, cpu, memory: 10, io: 0, gpu: 0, admin: false, paused: false, threads: 1, handles: 1, leak: null,
});
const app = (name: string, cpu: number, procs: Proc[], kind: App["kind"] = "app"): App => ({ key: name, name, path: `C:\\${name}.exe`, kind, vital: false, cpu, memory: 10, io: 0, gpu: 0, procs });
const APPS = [app("Терминал", 1, [proc(1)]), app("Сборщик", 40, [proc(2, 1, 40), proc(4, 2)], "background"), app("Ёлка", 5, [proc(3, 99, 5)])];
const BY_CPU = { by: "cpu", down: true } as const;

describe("диспетчер", () => {
  it("ищет по имени, пути и номеру процесса", () => {
    const names = (q: string) => pickApps(APPS, q, BY_CPU).map((a) => a.name);
    expect(names("")).toEqual(["Сборщик", "Ёлка", "Терминал"]);
    expect(names("елка")).toEqual(["Ёлка"]);
    expect(names("4")).toEqual(["Сборщик"]);
    expect(names("c:\\терм")).toEqual(["Терминал"]);
  });

  it("переключает порядок столбца", () => {
    expect(sortBy(BY_CPU, "cpu").down).toBe(false);
    expect(sortBy(BY_CPU, "memory")).toEqual({ by: "memory", down: true });
    expect(sortBy(BY_CPU, "name").down).toBe(false);
    expect(pickApps(APPS, "", { by: "name", down: false }).map((a) => a.name)).toEqual(["Ёлка", "Сборщик", "Терминал"]);
    expect(pickApps(APPS, "", { by: "name", down: true })[0].name).toBe("Терминал");
  });

  it("делит программы на разделы и не показывает пустые", () => {
    expect(groupApps(APPS).map((g) => [g.id, g.apps.length])).toEqual([["app", 2], ["background", 1]]);
  });

  it("строит дерево, а потерявшие родителя стоят в корне", () => {
    const rows = (q = "", closed: string[] = []) => treeOf(APPS, q, BY_CPU, new Set(closed)).map((b) => [b.proc.pid, b.depth]);
    expect(rows()).toEqual([[3, 0], [1, 0], [2, 1], [4, 2]]);
    expect(rows("", ["1:1"])).toEqual([[3, 0], [1, 0]]);
    expect(rows("4", ["1:1"])).toEqual([[1, 0], [2, 1], [4, 2]]);
    expect(rows("нет такого")).toEqual([]);
  });

  it("собирает всех потомков процесса", () => {
    expect(family(APPS, "1:1")).toEqual(["1:1", "2:1", "4:1"]);
    expect(family(APPS, "3:1")).toEqual(["3:1"]);
  });

  it("переводит маску ядер туда и обратно, и для 64 ядер", () => {
    expect(coresOf("5")).toEqual([0, 2]);
    expect(maskOf([0, 2])).toBe("5");
    expect(maskOf(coresOf("18446744073709551615"))).toBe("18446744073709551615");
  });

  it("пишет числа по-русски", () => {
    expect([0, 0.42, 9.96, 100].map(percent)).toEqual(["0 %", "0,4 %", "10 %", "100 %"]);
    expect([240, 11_520, 187_200].map(duration)).toEqual(["4 мин", "3 ч 12 мин", "2 дн 4 ч"]);
    expect(wallTime(null)).toBe("");
    expect(wallTime((Date.UTC(2026, 11, 29, 15, 30)) / 60_000)).toContain("15:30");
  });

  it("держит верх графика круглым и выше линии", () => {
    for (const v of [0, 900, 5000, 3e6, 7e11]) expect(ceiling(v)).toBeGreaterThanOrEqual(v * 1.1);
    expect(ceiling(3 * 1024 ** 2)).toBe(5 * 1024 ** 2);
    expect([heat(0, 100), heat(25, 100), heat(400, 100)]).toEqual([0, 0.5, 1]);
  });

  it("рвёт линию там, где данных не было", () => {
    expect(linePath([100, null, 0], 100)).toBe("M96.61 0.00M100.00 100.00");
  });

  it("собирает окно Linux из того же, что и пилюля", () => {
    const view = fromTasks([{ name: "bash", path: "", cpu: 4, memory: 80, members: [{ pid: 7, name: "bash" }, { pid: 8, name: "bash" }], vital: false, kind: "" }], { cpu: 9, memory: 40, gpu: null, down: 1, up: 2 } as never);
    expect(view.apps[0].procs.map((p) => p.id)).toEqual(["7:bash", "8:bash"]);
    expect(view.totals.memory.used / view.totals.memory.total).toBe(0.4);
    expect(groupApps(view.apps)).toHaveLength(1);
  });
});

it("switches process group labels and numeric display without changing process identity", () => {
  try {
    setLanguage("en");
    expect(groupApps(APPS).map(g => [g.id, g.title])).toEqual([["app", "Apps"], ["background", "Background processes"]]);
    expect(groupApps(APPS)[0].apps[0].name).toBe("Терминал");
    expect(percent(.42)).toBe("0.4 %");
    expect(duration(11520)).toBe("3 h 12 min");
    setLanguage("ru");
    expect(groupApps(APPS)[0].title).toBe("Программы");
    expect(percent(.42)).toBe("0,4 %");
  } finally { setLanguage("ru"); }
});
