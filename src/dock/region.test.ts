import { afterEach, expect, it, vi } from "vitest";
import { dockRegion, dockRects } from "./region";

const bar = { x: 70.5, y: 565, width: 400.25, height: 45 };
const tip = { x: 100.25, y: 525, width: 220.5, height: 30 };
const popup = { x: 650.25, y: 220, width: 190.5, height: 335 };
const a = [bar], b = [bar, tip], c = [bar, popup];
afterEach(() => vi.useRealTimers());

it("coalesces slow calls without letting an old acknowledgment overwrite current geometry", async () => {
  let ack!: () => void;
  const send = vi.fn<(rects: typeof a) => Promise<void>>()
    .mockImplementationOnce(() => new Promise<void>((done) => { ack = done; }))
    .mockResolvedValue(undefined);
  const region = dockRegion(send, vi.fn());
  region.update(a, "1000:620:1");
  region.update(b, "1000:620:1");
  region.update(c, "1000:620:1");
  expect(send.mock.calls).toEqual([[a]]);
  ack();
  await Promise.resolve();
  await Promise.resolve();
  expect(send.mock.calls).toEqual([[a], [c]]);
  region.update(c, "1000:620:1");
  expect(send).toHaveBeenCalledTimes(2);
  region.update(c, "1000:620:1.25");
  expect(send).toHaveBeenCalledTimes(3);
  await Promise.resolve();
  region.update(c, "1000:620:1.25", true);
  expect(send).toHaveBeenCalledTimes(4);
  region.dispose();
});

it("retries rejected region, abandons old retries, and bounds persistent failures", async () => {
  vi.useFakeTimers();
  const report = vi.fn(), send = vi.fn<(rects: typeof a) => Promise<void>>().mockRejectedValue("failure");
  const region = dockRegion(send, report);
  region.update(b, "viewport");
  await vi.advanceTimersByTimeAsync(0);
  expect(send).toHaveBeenCalledTimes(1);
  region.update(c, "viewport"); // old retry must never restore the tooltip
  await vi.advanceTimersByTimeAsync(1000);
  expect(send.mock.calls).toEqual([[b], [c], [c], [c], [c]]);
  expect(report).toHaveBeenCalledTimes(1);
  region.update(c, "viewport");
  await vi.advanceTimersByTimeAsync(10000);
  expect(send).toHaveBeenCalledTimes(5);
  send.mockResolvedValue(undefined);
  region.update(c, "viewport", true);
  await vi.advanceTimersByTimeAsync(0);
  expect(send).toHaveBeenCalledTimes(6);
  region.dispose();
  await vi.advanceTimersByTimeAsync(10000);
  expect(send).toHaveBeenCalledTimes(6);
});

it("retries a transient failure even without further layout changes", async () => {
  vi.useFakeTimers();
  const send = vi.fn<(rects: typeof a) => Promise<void>>().mockRejectedValueOnce("GDI failure").mockResolvedValue(undefined);
  const report = vi.fn(), region = dockRegion(send, report);
  region.update(c, "viewport");
  await vi.advanceTimersByTimeAsync(100);
  expect(send.mock.calls).toEqual([[c], [c]]);
  await vi.advanceTimersByTimeAsync(10000);
  expect(send).toHaveBeenCalledTimes(2);
  expect(report).not.toHaveBeenCalled();
  region.dispose();
});

it("covers the settled popup and entrance animation, not the transparent desktop", () => {
  const regions = dockRects(bar, [popup], 620, false, false, 10, 22);
  expect(regions[0]).toEqual({ x: 60.5, y: 543, width: 420.25, height: 77 });
  expect(regions[1]).toEqual({ x: 644.25, y: 214, width: 202.5, height: 350 });
  const hit = (x: number, y: number) => regions.some((r) => x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height);
  expect(hit(700, 228)).toBe(true);
  expect(hit(700, 562)).toBe(true);
  expect(hit(520, 400)).toBe(false);
  expect(dockRects(bar, [], 620, false, true, 10, 22)).toEqual([{ x: bar.x, y: 618, width: bar.width, height: 2 }]);
  expect(dockRects({ ...bar, y: 10 }, [tip], 620, true, false, 6, 6)[0]).toEqual({ x: 64.5, y: 0, width: 412.25, height: 61 });
});
