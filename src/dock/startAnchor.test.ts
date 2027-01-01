import { expect, it } from "vitest";
import { barCenter } from "./startAnchor";

it("centers on the live bar at any offset and after its width changes", () => {
  expect(barCenter({left: 20, width: 500}, 1920)).toBe(270);
  expect(barCenter({left: 710, width: 500}, 1920)).toBe(960);
  expect(barCenter({left: 1400, width: 500}, 1920)).toBe(1650);
  expect(barCenter({left: 1400, width: 300}, 1920)).toBe(1550);
  expect(barCenter({left: 0, width: 1920}, 1920)).toBe(960);
});

it("uses the visible intersection and handles unavailable geometry safely", () => {
  expect(barCenter({left: -30, width: 230}, 400)).toBe(100);
  expect(barCenter({left: 300, width: 200}, 400)).toBe(350);
  expect(barCenter({left: 600, width: 200}, 400)).toBe(200);
  expect(barCenter({left: 10, width: 0}, 400)).toBe(200);
  expect(barCenter(null, 400)).toBe(200);
});
