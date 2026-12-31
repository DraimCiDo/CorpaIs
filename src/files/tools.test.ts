import { describe, expect, it } from "vitest";
import { extra, left } from "./groups";
import { HOME, TAGS, crumbs, parentOf, tagOf, tagged, titleOf, toEntry } from "./model";
import { told } from "./pairs";
import { Rect, Spot, hit, insides, pathOf, squares, tiles, without } from "./treemap";

const spots: Spot[] = [["C:\\", -1, 1000, -10], ["а", 0, 600, -3], ["фильм.mkv", 1, 500, 3], ["б.zip", 0, 300, 6]];
const room: Rect = { x: 0, y: 0, w: 600, h: 400 };

describe("карта места", () => {
  it("даёт каждому площадь по размеру, и никто никого не закрывает", () => {
    const sizes = [600, 300, 200, 90, 40, 10];
    const { places, left: rest } = squares(sizes, 2000, room);
    places.forEach((p, i) => expect(p.w * p.h).toBeCloseTo((sizes[i] / 2000) * 240_000, 3));
    expect(rest.w * rest.h).toBeCloseTo((760 / 2000) * 240_000, 3);
    const all = [...places, rest];
    for (const [i, a] of all.entries()) for (const b of all.slice(i + 1)) {
      const wide = Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x);
      const tall = Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y);
      expect(wide < 1e-6 || tall < 1e-6).toBe(true);
    }
    expect(squares([], 0, room).places).toEqual([]);
  });

  it("рисует папку раньше содержимого и находит то, что под указателем", () => {
    const all = tiles(spots, insides(spots), 0, room);
    const film = all.find((t) => t.spot === 2)!;
    expect(all.findIndex((t) => t.spot === 1)).toBeLessThan(all.indexOf(film));
    expect(hit(all, film.x + 5, film.y + 5)).toBe(film);
    expect(tiles(spots, insides(spots), 1, room).some((t) => t.spot === 3)).toBe(false);
  });

  it("убирает удалённое и уменьшает папки над ним", () => {
    expect(pathOf(spots, 2, "C:\\")).toBe("C:\\а\\фильм.mkv");
    expect(without(spots, "C:\\", new Set(["C:\\а\\фильм.mkv"]))).toEqual([["C:\\", -1, 500, -10], ["а", 0, 100, -3], ["б.zip", 0, 300, 6]]);
    expect(without(spots, "C:\\", new Set(["C:\\а"]))).toEqual([["C:\\", -1, 400, -10], ["б.zip", 0, 300, 6]]);
  });
});

describe("повторы, метки и пары", () => {
  it("лишние — все, кроме самого старого", () => {
    const groups = [{ size: 5, files: [["1", 1], ["2", 2], ["3", 3]] as [string, number][] }, { size: 4, files: [["4", 1], ["5", 2]] as [string, number][] }];
    expect(extra(groups)).toEqual(["2", "3", "5"]);
    expect(left(groups, new Set(["1", "5"]))).toEqual([{ size: 5, files: [["2", 2], ["3", 3]] }]);
  });

  it("метка открывается как место", () => {
    const red = tagged("red");
    expect([tagOf(red), parentOf(red), titleOf(red), crumbs(red).length, tagOf("C:\\")]).toEqual([TAGS[0], HOME, "Метка: красная", 1, undefined]);
    expect([toEntry("C:\\d", ["а", 1, 0, 3 << 4]).tag, toEntry("C:\\d", ["а", 1, 0, 9]).tag]).toEqual([3, 0]);
  });

  it("говорит, чем кончилась синхронизация", () => {
    const done = { ask: null, came: [1, 4] as [number, number], went: [0, 2] as [number, number], both: 0, troubles: [], more: 0, again: false, stopped: false };
    expect(told(done)).toBe("Готово: вправо скопировано: 4, влево скопировано: 1, убрано: 2");
    expect(told({ ...done, came: [0, 0], went: [0, 0] })).toBe("Готово");
  });
});
