import { describe, expect, it } from "vitest";
import { cardSize, distance, fitted, spot } from "./carousel";

const screen = { width: 1920, height: 1080 };

describe("ряд Alt+Tab", () => {
  it("идёт по кругу короткой стороной", () => {
    expect(distance(0, 0, 5)).toBe(0);
    expect(distance(4, 0, 5)).toBe(-1);
    expect(distance(0, 4, 5)).toBe(1);
    expect(distance(1, -4, 5)).toBe(0);
    expect(distance(1, 0, 2)).toBe(1);
  });

  it("выбранная посередине, соседние меньше и не задевают её", () => {
    const [middle, right, left] = [spot(0, screen), spot(1, screen), spot(-1, screen)];
    expect(middle.x + middle.width / 2).toBe(960);
    expect(middle.width).toBe(cardSize(1920, 1080).width);
    expect(right.width).toBeLessThan(middle.width);
    expect(right.x).toBeGreaterThan(middle.x + middle.width);
    expect(left.x + left.width).toBeLessThan(middle.x);
    expect(spot(3, screen).opacity).toBe(0);
  });

  it("картинка окна сохраняет свои пропорции", () => {
    const room = { x: 10, y: 20, width: 400, height: 200 };
    expect(fitted(1, room)).toEqual({ x: 110, y: 20, width: 200, height: 200 });
    expect(fitted(4, room)).toEqual({ x: 10, y: 70, width: 400, height: 100 });
  });
});
