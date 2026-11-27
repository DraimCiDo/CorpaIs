import { describe, expect, it } from "vitest";
import { normalize, wavePath } from "./wave";

const base = { center: 380, width: 300, bottom: 38, radius: 18, phase: 0, byFrequency: false };
const heights = (d: string) => [...d.matchAll(/[ML] [\d.]+ ([\d.]+)/g)].map((m) => Number(m[1]));

describe("волна под островом", () => {
  it("в тишине ровная, при звуке поднимается", () => {
    expect(Math.max(...heights(wavePath({ ...base, bands: [0, 0, 0] })))).toBe(42);
    expect(Math.max(...heights(wavePath({ ...base, bands: [0.5, 0.5, 0.5] })))).toBeGreaterThan(46);
  });
  it("по частотам низкие слева", () => {
    const ys = heights(wavePath({ ...base, bands: [1, 0.5, 0, 0], byFrequency: true }));
    const half = Math.floor(ys.length / 2);
    expect(Math.max(...ys.slice(0, half))).toBeGreaterThan(Math.max(...ys.slice(half)) + 3);
  });
  it("усиливает тихое и не раздувает тишину", () => {
    expect(Math.max(...normalize([0.1, 0.05], 0).bands)).toBeCloseTo(0.9);
    expect(normalize([0.005, 0.001], 0).bands).toEqual([0, 0]);
  });
  it("не рисуется в слишком узком острове", () => {
    expect(wavePath({ ...base, width: 10, bands: [1] })).toBe("");
  });
});
