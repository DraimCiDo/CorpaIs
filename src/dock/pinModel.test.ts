import { afterEach, expect, it } from "vitest";
import { groupWindows, type Pin } from "./groups";
import { canonicalPinTarget, hasPin, pinIndex, pinLaunch, pinsOf, pinTarget, reorderPin } from "./pinModel";
import { answers, mock } from "../mock";

const pin = (target: string, name = target): Pin => ({ target, name, app: "", exe: "" });
const a = pin("C:\\Apps\\One.exe"), b = pin("C:\\Apps\\Two.exe"), c = pin("C:\\Apps\\Three.exe");

it("empty Start/Search never falls back to taskbar pins, and target identity survives game aliases", () => {
  const dock = { pins: [a], startPins: [], searchPins: [] };
  expect(pinsOf(dock, "taskbar")).toEqual([a]);
  expect(pinsOf(dock, "start")).toEqual([]);
  expect(pinsOf(dock, "search")).toEqual([]);
  const game = { ...pin("shell:AppsFolder\\Deadlock"), game_url: "steam://rungameid/1422450" };
  expect(pinTarget(game)).toBe("shell:AppsFolder\\Deadlock");
  expect(pinLaunch(game)).toBe("steam://rungameid/1422450");
});

it("matches only exact or unique conservative alias, never merges arguments or opaque URIs", () => {
  expect(hasPin([a], "c:/apps/one.EXE")).toBe(true);
  expect(hasPin([a], "C:\\Apps\\One.exe --profile X")).toBe(false);
  expect(hasPin([pin("shell:AppsFolder\\Microsoft.Windows.Explorer")], "SHELL:APPSFOLDER\\MICROSOFT.WINDOWS.EXPLORER")).toBe(true);
  expect(canonicalPinTarget("shell:AppsFolder\\A$")).toBeNull();
  expect(canonicalPinTarget("C:\\A\u007f.exe")).toBeNull();
  expect(hasPin([pin("myapp://Case?x=1")], "myapp://case?x=1")).toBe(false);
  expect(pinIndex([a, pin("c:\\apps\\one.exe")], "C:/APPs/One.EXE")).toBe(-1);
  expect(pinIndex([a, pin("c:\\apps\\one.exe")], a.target)).toBe(0);
});

it("reorders by one target plus a stable next neighbor and preserves DOM key", () => {
  expect(reorderPin([a,b,c], 0, 1)).toEqual({ kind: "move", target: a.target, before: c.target });
  expect(reorderPin([a,b,c], 0, 2)).toEqual({ kind: "move", target: a.target, before: null });
  expect(reorderPin([a,b,c], 2, 0)).toEqual({ kind: "move", target: c.target, before: a.target });
  expect(reorderPin([a,b,c], 0, 0)).toBeNull();
  const before = groupWindows([a,b,c], []).map((g) => g.key);
  const after = groupWindows([c,a,b], []).map((g) => g.key);
  expect(after).toEqual([before[2],before[0],before[1]]);
});

const oldSettings = answers.settings_get;
const oldImports = answers.dock_windows_pins;
afterEach(() => {
  answers.settings_get = oldSettings;
  answers.dock_windows_pins = oldImports;
});

it("preview mock imports only taskbar once, saves independent groups and resists stale settings snapshots", async () => {
  answers.settings_get = { language:"ru", dock:{ pins:[], startPins:[], searchPins:[], imported:false } };
  const stale = answers.settings_get;
  answers.dock_windows_pins = [a,b];
  await mock("dock_pins_update",{ scope:"taskbar", operation:{kind:"import"} });
  await mock("dock_pins_update",{ scope:"start", operation:{kind:"add", pin:c} });
  await mock("dock_pins_update",{ scope:"search", operation:{kind:"add", pin:a} });
  await mock("dock_pins_update",{ scope:"taskbar", operation:{kind:"move", target:b.target, before:a.target} });
  await mock("settings_save",{settings:stale});
  expect(answers.settings_get).toMatchObject({dock:{pins:[b,a],startPins:[c],searchPins:[a],imported:true}});
  await mock("dock_pins_update",{ scope:"start", operation:{kind:"remove", target:c.target} });
  await mock("dock_pins_update",{ scope:"search", operation:{kind:"remove", target:a.target} });
  await mock("dock_pins_update",{ scope:"taskbar", operation:{kind:"import"} });
  expect(answers.settings_get).toMatchObject({dock:{pins:[b,a],startPins:[],searchPins:[],imported:true}});
});
