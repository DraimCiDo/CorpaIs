import { expect, test, vi } from "vitest";
import { clipGlassShape, corner, effectiveGlassOpacity, GlassShape, glassSender, visibleGlassShape, withBlur } from "./glass";
import { DEFAULTS } from "./settings";

vi.mock("./bridge", () => ({ call: async () => undefined, subscribe: () => () => {}, inTauri: false }));

const shape = (x: number): GlassShape => ({ x, y: 0, width: 10, height: 5, radius: [0, 0, 4, 4] });

test("enabling blur caps the effective tint without overwriting saved opacity", () => {
  const own = { ...DEFAULTS, opacityClosed: 95, opacityOpen: 72, dock: { ...DEFAULTS.dock, opacity: 60 } };
  const on = { ...own, ...withBlur(own, true) };
  expect([on.blur, on.opacityClosed, on.opacityOpen, on.dock.opacity]).toEqual([true, 95, 72, 60]);
  expect([95, 72, 60].map((x) => effectiveGlassOpacity(x, true))).toEqual([72, 72, 60]);
  expect([95, 72, 60].map((x) => effectiveGlassOpacity(x, false))).toEqual([95, 72, 60]);
  expect({ ...on, ...withBlur(on, false) }).toEqual(own);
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


test("backdrop failure does not activate translucent colors and retries same geometry", async () => {
  vi.useFakeTimers();
  try {
    const report = vi.fn();
    const paint = vi.fn();
    const send = vi.fn().mockRejectedValueOnce(new Error("unavailable")).mockResolvedValue(undefined);
    const put = glassSender(send, paint, report);
    put([shape(1)], 1);
    await vi.advanceTimersByTimeAsync(0);
    expect(paint).toHaveBeenLastCalledWith(false);
    expect(send).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(180);
    expect(send).toHaveBeenCalledTimes(2);
    expect(paint).toHaveBeenLastCalledWith(true);
    put([], 1);
    await vi.advanceTimersByTimeAsync(0);
    expect(send).toHaveBeenLastCalledWith([], false);
    expect(paint).toHaveBeenLastCalledWith(false);
  } finally { vi.useRealTimers(); }
});

test("persistent failures are bounded even during animation; off cancels stale retries", async () => {
  vi.useFakeTimers();
  try {
    const paint = vi.fn();
    const send = vi.fn().mockRejectedValue(new Error("unavailable"));
    const put = glassSender(send, paint, vi.fn());
    for (let i = 0; i < 80; i++) {
      put([shape(i)], 1);
      await vi.advanceTimersByTimeAsync(16);
    }
    expect(send).toHaveBeenCalledTimes(3);
    expect(paint.mock.calls.flat()).not.toContain(true);
    send.mockResolvedValue(undefined);
    put([], 1);
    await vi.advanceTimersByTimeAsync(0);
    expect(send).toHaveBeenLastCalledWith([], false);
    put([], 1, true);
    await vi.advanceTimersByTimeAsync(0);
    expect(send).toHaveBeenLastCalledWith([], true);
    expect(paint).toHaveBeenLastCalledWith(true);
  } finally { vi.useRealTimers(); }
});

test("disabling during in-flight drawing cannot flash a transparent panel", async () => {
  let finish = () => {};
  const paint = vi.fn();
  const send = vi.fn().mockImplementationOnce(() => new Promise<void>((resolve) => { finish = resolve; })).mockResolvedValue(undefined);
  const put = glassSender(send, paint, vi.fn());
  put([shape(2)], 1);
  put([], 1);
  finish();
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(send).toHaveBeenLastCalledWith([], false);
  expect(paint.mock.calls.flat()).not.toContain(true);
  expect(paint).toHaveBeenLastCalledWith(false);
});


test("backdrop shapes cannot paint outside their scroll viewport", () => {
  const pane = { x: 0, y: 12, width: 120, height: 100, radius: [20, 20, 20, 20] } as GlassShape;
  expect(clipGlassShape(pane, { x: 0, y: 7, width: 100, height: 82 })).toEqual({ x: 0, y: 12, width: 100, height: 77, radius: [20, 20, 20, 20] });
  expect(clipGlassShape(pane, { x: 0, y: 90, width: 100, height: 4 })?.radius).toEqual([2, 2, 2, 2]);
  expect(clipGlassShape(pane, { x: 0, y: 120, width: 100, height: 82 })).toBe(null);
});

test("fixed Start still has visible glass inside a zero-height body and clips its scrolling panes", () => {
  const box = (x: number, y: number, width: number, height: number, parentElement: HTMLElement | null, position = "static", overflow = "visible") => ({
    parentElement, getBoundingClientRect: () => ({ x, y, width, height }),
    offsetWidth: width, offsetHeight: height, clientWidth: width, clientHeight: height,
    clientLeft: 0, clientTop: 0,
    css: { position, overflowX: overflow, overflowY: overflow, borderTopLeftRadius: "0px", borderTopRightRadius: "0px", borderBottomRightRadius: "0px", borderBottomLeftRadius: "0px" },
  }) as unknown as HTMLElement;
  const html = box(0, 0, 100, 0, null, "static", "hidden");
  const body = box(0, 0, 100, 0, html, "static", "hidden");
  const root = box(0, 0, 100, 100, body, "fixed");
  const scroll = box(8, 8, 84, 64, root, "static", "auto");
  const content = box(8, 48, 84, 70, scroll);
  const footer = box(8, 80, 84, 12, root);
  vi.stubGlobal("document", { documentElement: html, body });
  vi.stubGlobal("window", { innerWidth: 100, innerHeight: 100 });
  vi.stubGlobal("getComputedStyle", (el: HTMLElement) => (el as HTMLElement & { css: CSSStyleDeclaration }).css);
  try {
    expect(visibleGlassShape(content)).toEqual({ x: 8, y: 48, width: 84, height: 24, radius: [0, 0, 0, 0] });
    expect(visibleGlassShape(footer)).toEqual({ x: 8, y: 80, width: 84, height: 12, radius: [0, 0, 0, 0] });
  } finally { vi.unstubAllGlobals(); }
});
