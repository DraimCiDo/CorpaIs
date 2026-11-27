import { describe, expect, it } from "vitest";
import { placeList } from "./place";

const bounds = { left: 100, top: 0, right: 500, bottom: 300 };

describe("место выпадающего списка", () => {
  it("раскрывается вниз под кнопкой", () => {
    expect(placeList({ left: 120, top: 20, right: 220, bottom: 44 }, { width: 150, height: 90 }, bounds))
      .toEqual({ left: 120, top: 48, width: 152, maxHeight: 92 });
  });
  it("у нижнего правого угла раскрывается вверх и влево", () => {
    const place = placeList({ left: 420, top: 260, right: 490, bottom: 284 }, { width: 200, height: 120 }, bounds);
    expect(place.top + place.maxHeight).toBe(256);
    expect(place.left + place.width).toBeLessThanOrEqual(494);
  });
  it("длинный список не выходит за границы", () => {
    const place = placeList({ left: 120, top: 100, right: 220, bottom: 124 }, { width: 900, height: 900 }, bounds);
    expect(place.left).toBe(106);
    expect(place.width).toBe(388);
    expect(place.top + place.maxHeight).toBeLessThanOrEqual(294);
  });
});
