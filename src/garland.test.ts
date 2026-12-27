import { describe, expect, it } from "vitest";
import { garland } from "./garland";

describe("гирлянда", () => {
  it("капсулу обходит кругом, у выреза верх пуст", () => {
    const capsule = garland(260, 38, 18, 6);
    expect(capsule.some((l) => l.y < 7 && l.x > 40 && l.x < 220)).toBe(true);
    const notch = garland(260, 38, 18, 0);
    expect(Math.min(...notch.map((l) => l.y))).toBeGreaterThanOrEqual(12);
  });
  it("лампочки лежат на крае и нигде не теряются", () => {
    for (const lamps of [garland(260, 38, 18, 6), garland(260, 52, 18, 0), garland(180, 38, 19, 6)]) {
      for (const { x, y } of lamps) {
        expect(Number.isFinite(x) && Number.isFinite(y)).toBe(true);
        expect(x).toBeGreaterThanOrEqual(-0.01);
        expect(y).toBeLessThanOrEqual(58.01);
      }
    }
    const hanging = garland(260, 38, 18, 6).filter((l) => l.hanging);
    expect(hanging.every((l) => l.y === 44 && l.angle === 0)).toBe(true);
  });
});
