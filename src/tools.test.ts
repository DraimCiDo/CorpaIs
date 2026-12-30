import { expect, it } from "vitest";
import { isWanted } from "./behavior";
import type { Task } from "./bridge";
import { dockLamps } from "./garland";
import { groupTasks, sortTasks } from "./tasks";
import { commonTargets, kindOf, targetsOf } from "./convert";
import { change, duration, lastWeek, totalOf } from "./screenTime";

it("для файла предлагаются подходящие форматы", () => {
  expect(kindOf("C:\\Видео\\клип.MP4")).toBe("video");
  expect(targetsOf("клип.mp4")).toEqual(["mp3", "wav", "m4a", "flac"]);
  expect(targetsOf("фото.jpeg")).not.toContain("jpg");
  expect(targetsOf("документ.docx")).toEqual([]);
  expect(commonTargets(["a.mp4", "b.wav"])).toEqual(["mp3", "m4a", "flac"]);
  expect(commonTargets(["a.mp4", "b.png"])).toEqual([]);
  expect(commonTargets([])).toEqual([]);
});

it("экранное время складывается по дням", () => {
  const week = lastWeek([{ day: "2026-12-30", programs: [{ name: "a", path: "", seconds: 90 }, { name: "b", path: "", seconds: 30 }] }], new Date(2026, 11, 31));
  expect(week).toHaveLength(7);
  expect(week[5].day).toBe("2026-12-30");
  expect(totalOf(week[5])).toBe(120);
  expect(totalOf(week[6])).toBe(0);
  expect(duration(3600 * 2 + 65)).toBe("2 ч 1 мин");
  expect(duration(3600)).toBe("1 ч");
  expect(duration(20)).toBe("меньше минуты");
  expect(change(5400, 3600)).toBe("50 % больше, чем вчера");
  expect(change(100, 0)).toBe("");
});

it("выключенные карточки оставляют ответы на свои действия", () => {
  expect(isWanted("volume", false)).toBe(false);
  expect(isWanted("screenshot", false)).toBe(true);
  expect(isWanted("volume", true)).toBe(true);
});

it("в диспетчере сначала открытые программы", () => {
  const task = (name: string, kind: Task["kind"], memory: number): Task => ({ name, kind, memory, path: name, cpu: 0, members: [], vital: false });
  const list = [task("svchost", "system", 9), task("Steam", "app", 5), task("служба", "background", 7), task("Firefox", "app", 8)];
  expect(groupTasks(sortTasks(list, "memory", "")).map((g) => g.tasks.map((t) => t.name))).toEqual([["Firefox", "Steam"], ["служба"], ["svchost"]]);
  expect(groupTasks([task("bash", "", 1)])).toHaveLength(1);
});

it("гирлянда прижатой панели висит только на свободных сторонах", () => {
  const bottom = dockLamps(600, 48, 17, { shape: "edge", edge: "bottom", width: "full" });
  expect(bottom.length).toBeGreaterThan(10);
  expect(bottom.every((l) => l.y === 0 && l.angle === 180)).toBe(true);
  expect(dockLamps(600, 48, 17, { shape: "edge", edge: "top", width: "full" }).every((l) => l.y === 48)).toBe(true);
  expect(dockLamps(600, 48, 17, { shape: "island", edge: "bottom", width: "fit" }).some((l) => l.y === 0)).toBe(true);
});
