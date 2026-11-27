import { describe, expect, it } from "vitest";
import { islandPath } from "./shape";
import { normalize, wavePath } from "./wave";

const base = { center: 380, width: 300, bottom: 38, radius: 18, phase: 0, byFrequency: false };
const heights = (d: string) => [...d.matchAll(/[ML] [\d.]+ ([\d.]+)/g)].map((m) => Number(m[1]));

describe("волна под островом", () => {
  it("в тишине ровная, при звуке растут острия", () => {
    expect(Math.max(...heights(wavePath({ ...base, bands: [0, 0, 0] })))).toBe(36);
    const loud = heights(wavePath({ ...base, bands: [0.5, 0.5, 0.5] }));
    expect(Math.max(...loud)).toBeGreaterThan(40);
    expect(Math.min(...loud)).toBe(36);
  });
  it("по частотам низкие слева", () => {
    const ys = heights(wavePath({ ...base, bands: [1, 0.5, 0, 0], byFrequency: true }));
    const half = Math.floor(ys.length / 2);
    expect(Math.max(...ys.slice(0, half))).toBeGreaterThan(Math.max(...ys.slice(half)) + 3);
  });
  it("край самого острова повторяет линию", () => {
    const spikes = { bands: [0.5, 0.5], phase: 0, byFrequency: false };
    const edge = islandPath({ center: 380, width: 300, height: 38, radius: 18, pullX: 0, pull: 0, spikes });
    const line = wavePath({ ...base, bands: [0.5, 0.5] });
    // Посередине острие и на форме, и на линии, с одним и тем же вылетом.
    const at = (d: string) => Number(d.match(/L 380\.0 ([\d.]+)/)![1]);
    expect(at(edge) - 38).toBeCloseTo(at(line) - 36, 1);
    expect(at(edge)).toBeGreaterThan(40);
  });
  it("усиливает тихое и не раздувает тишину", () => {
    expect(Math.max(...normalize([0.1, 0.05], 0).bands)).toBeCloseTo(0.9);
    expect(normalize([0.005, 0.001], 0).bands).toEqual([0, 0]);
  });
  it("не рисуется в слишком узком острове", () => {
    expect(wavePath({ ...base, width: 10, bands: [1] })).toBe("");
  });
});
