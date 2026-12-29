import { expect, it } from "vitest";
import { isWanted } from "./behavior";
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
