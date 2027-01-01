import { describe, expect, it } from "vitest";
import { setLanguage } from "../i18n";
import { DockWindow, Pin, clickAction, groupWindows, isShown, middleAction, monthDays, move, nameOf, numberAction, sameProgram, taskTargets, trayClickKind } from "./groups";

const pin = (name: string, app = "", exe = ""): Pin => ({ name, target: name, app, exe });
const win = (id: number, change: Partial<DockWindow> = {}): DockWindow => ({ id, title: `Окно ${id}`, app: "", exe: "", name: "", screen: 0, active: false, flashing: false, minimized: false, ...change });

describe("кнопки панели", () => {
  it("окна встают к своим закреплениям, остальные — после них", () => {
    const groups = groupWindows(
      [pin("Проводник", "Microsoft.Windows.Explorer"), pin("Discord", "", "C:\\D\\Update.exe")],
      [win(1, { exe: "C:\\N\\notepad.exe" }), win(2, { app: "Microsoft.Windows.Explorer" }), win(3, { exe: "C:\\D\\app-1.0.9\\Discord.exe" }), win(4, { exe: "c:\\n\\Notepad.exe" })],
    );
    expect(groups.map((g) => g.windows.map((w) => w.id))).toEqual([[2], [3], [1, 4]]);
  });

  it("все окна папок встают к закреплённому Проводнику", () => {
    const exe = "C:\\Windows\\explorer.exe";
    const groups = groupWindows(
      [pin("File Explorer", "Microsoft.Windows.Explorer", "File Explorer")],
      [win(1, { exe }), win(2, { app: "Microsoft.Windows.Explorer", exe }), win(3, { app: "Microsoft.Windows.ControlPanel", exe })],
    );
    expect(groups.map((g) => g.windows.map((w) => w.id))).toEqual([[1, 2], [3]]);
    expect(groupWindows([], [win(1, { exe }), win(2, { app: "Microsoft.Windows.Explorer", exe })])).toHaveLength(1);
  });

  it("сайт-программа не попадает к браузеру", () => {
    const groups = groupWindows([pin("Chrome", "", "C:\\chrome.exe")], [win(1, { app: "Chrome._crx_abc", exe: "C:\\chrome.exe" })]);
    expect(groups[0].windows).toEqual([]);
    expect(groups).toHaveLength(2);
  });

  it("узнаёт программу по папке версии и помощнику", () => {
    expect(sameProgram("C:\\S\\steam.exe", "C:\\S\\bin\\cef\\steamwebhelper.exe")).toBe(true);
    expect(sameProgram("C:\\S\\steam.exe", "C:\\S\\game\\game.exe")).toBe(false);
    expect(sameProgram("C:\\D\\app-1.0\\D.exe", "C:\\D\\app-2.0\\D.exe")).toBe(true);
    expect(sameProgram("", "")).toBe(false);
  });

  it("щелчок открывает, сворачивает или предлагает выбор", () => {
    expect(clickAction({ windows: [] })).toEqual({ do: "launch" });
    expect(clickAction({ windows: [win(1, { active: true })] })).toEqual({ do: "minimize", id: 1 });
    expect(clickAction({ windows: [win(1, { active: true, minimized: true })] })).toEqual({ do: "activate", id: 1 });
    expect(clickAction({ windows: [win(1), win(2)] })).toEqual({ do: "choose" });
    expect(numberAction({ windows: [win(1), win(2, { active: true })] })).toEqual({ do: "activate", id: 1 });
  });

  it("средняя кнопка не закрывает всё сразу", () => {
    expect(middleAction({ windows: [win(1), win(2)] }, true)).toEqual({ do: "choose" });
    expect(middleAction({ windows: [win(1), win(2, { active: true })] }, true)).toEqual({ do: "close", id: 2 });
    expect(middleAction({ windows: [win(1)] }, false)).toEqual({ do: "launch" });
  });

  it("завершение относится только к открытым и доступным окнам выбранной группы", () => {
    const target = { id: 1, pid: 23, started: "134000000000000001" };
    const other = { id: 2, pid: 23, started: "134000000000000001" };
    expect(taskTargets({ windows: [] })).toEqual([]);
    expect(taskTargets({ windows: [win(1)] })).toEqual([]);
    expect(taskTargets({ windows: [win(1, { end_task: target }), win(2)] })).toEqual([]);
    expect(taskTargets({ windows: [win(1, { end_task: target }), win(2, { end_task: other })] })).toEqual([target, other]);
  });

  it("localizes only the fallback label; native app names and paths are left alone", () => {
    const empty = { pin: null, app: "", exe: "", windows: [] };
    try {
      setLanguage("ru");
      expect(nameOf(empty, new Map())).toBe("Программа");
      setLanguage("en");
      expect(nameOf(empty, new Map())).toBe("App");
      expect(nameOf({ ...empty, app: "Some.App" }, new Map([["some.app", "Калькулятор"]]))).toBe("Калькулятор");
      expect(nameOf({ ...empty, pin: pin("Мои файлы") }, new Map())).toBe("Мои файлы");
    } finally { setLanguage("ru"); }
  });

  it("перестановка и имена", () => {
    expect(move(["а", "б", "в"], 0, 2)).toEqual(["б", "в", "а"]);
    expect(nameOf({ pin: null, app: "", exe: "C:\\x\\Code.exe", windows: [] }, new Map())).toBe("Code");
    expect(nameOf({ pin: null, app: "Some.App", exe: "", windows: [] }, new Map([["some.app", "Калькулятор"]]))).toBe("Калькулятор");
    expect(nameOf({ pin: null, app: "", exe: "C:\\S\\steamwebhelper.exe", windows: [win(1, { name: "Steam" })] }, new Map())).toBe("Steam");
  });
});

describe("значки у часов", () => {
  it("отправляет одну последовательность нативных событий на двойной щелчок", () => {
    expect([0, 1, 2, 3].map(trayClickKind)).toEqual(["left", "left", "double", "left"]);
  });
  it("явный выбор переживает изменение Windows и старого ключа", () => {
    const icon = { key: "path", legacyKey: "a", promoted: false };
    expect(isShown(icon, [], [])).toBe(false);
    expect(isShown(icon, ["a"], [])).toBe(true);
    expect(isShown(icon, ["path"], ["a"])).toBe(true);
    expect(isShown({ ...icon, promoted: true }, ["a"], ["path"])).toBe(false);
    expect(isShown({ ...icon, key: "", legacyKey: null }, [""], [])).toBe(false);
    // A was shown with path alias, B made the path ambiguous, A was
    // hidden by GUID alone; B quits and the old alias must NOT show A again.
    expect(isShown({ key: "guid", aliasKey: "path", promoted: false }, ["path"], ["guid"])).toBe(false);
    expect(isShown({ key: "guid", aliasKey: "path", promoted: false }, ["path"], [])).toBe(true);
    expect(isShown({ key: "guid", aliasKey: null, promoted: true }, ["path"], ["guid"])).toBe(false);
  });
});

it("календарь начинается с понедельника", () => {
  const cells = monthDays(2026, 11);
  expect(cells[0]).toBeNull();
  expect(cells[1]).toBe(1);
  expect(cells.length % 7).toBe(0);
});
