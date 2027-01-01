import { expect, test, vi } from "vitest";
import { corner, GlassShape, glassSender, withBlur } from "./glass";
import { DEFAULTS } from "./settings";

vi.mock("./bridge", () => ({ call: async () => undefined, subscribe: () => () => {}, inTauri: false }));

const shape = (x: number): GlassShape => ({ x, y: 0, width: 10, height: 5, radius: [0, 0, 4, 4] });

test("плотные окна становятся прозрачнее, а потом возвращаются", () => {
  const on = { ...DEFAULTS, ...withBlur(DEFAULTS, true) };
  expect([on.blur, on.opacityClosed, on.opacityOpen, on.dock.opacity]).toEqual([true, 72, 72, 72]);
  const off = withBlur(on, false);
  expect([off.opacityClosed, off.opacityOpen, off.dock?.opacity]).toEqual([100, 100, 88]);
});
test("прозрачность, выбранная человеком, не меняется", () => {
  const own = { ...DEFAULTS, opacityOpen: 40 };
  expect(withBlur(own, true).opacityOpen).toBe(40);
  expect(withBlur({ ...own, blur: true }, false).opacityOpen).toBe(40);
});
test("уходит только последняя форма, и повторно её не шлют", async () => {
  const got: GlassShape[][] = [];
  let free = () => {};
  const put = glassSender((s) => { got.push(s); return new Promise<void>((r) => (free = r)); });
  put([shape(0)], 1.5);
  put([shape(1)], 1.5);
  put([shape(2)], 1.5);
  free();
  await new Promise((r) => setTimeout(r));
  free();
  await new Promise((r) => setTimeout(r));
  put([shape(2)], 1.5);
  expect(got.map((s) => s[0].x)).toEqual([0, 3]);
  expect(got[0][0]).toEqual({ x: 0, y: 0, width: 15, height: 8, radius: [0, 0, 6, 6] });
});
test("скругление в процентах и больше половины стороны", () => {
  expect([corner("50%", 48, 48), corner("999px", 200, 40), corner("26px", 200, 100), corner("0px", 9, 9)]).toEqual([24, 20, 26, 0]);
});
