import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { CHARACTERS, Character, MOODS, hasBody } from "./Character";
import { SPRITES } from "./sprites";

const ids = CHARACTERS.map(([id]) => id).filter(hasBody);

describe("персонажи", () => {
  it("нарисованы все, кроме самого острова", () => {
    expect(ids.sort()).toEqual(Object.keys(SPRITES).sort());
    expect(CHARACTERS.filter(([id]) => !hasBody(id)).map(([id]) => id)).toEqual(["liquid", "none"]);
  });
  it.each(ids)("%s: у каждой реакции свой рисунок", (kind) => {
    const drawn = MOODS.map(([mood]) => renderToStaticMarkup(<Character kind={kind} mood={mood} />).replace(/^<svg[^>]*>/, ""));
    expect(new Set(drawn).size).toBe(MOODS.length);
  });
  it.each(ids)("%s: строки рисунка одной ширины", (kind) => {
    const { body, poses = {} } = SPRITES[kind];
    for (const pose of [body, ...Object.values(poses)].flat()) {
      if (!pose) continue;
      const rows = pose.trim().split("\n").slice(1).map((row) => row.trim().length);
      expect(new Set(rows).size).toBe(1);
    }
  });
});
