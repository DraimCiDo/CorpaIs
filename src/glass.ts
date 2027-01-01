// Размытый фон окон. Размывает сама Windows, а окно сообщает ей свою форму.
import { useEffect, useLayoutEffect, useState } from "react";
import { call, subscribe } from "./bridge";
import { linux } from "./platform";
import type { Settings } from "./settings";

/** Прямоугольник в пикселях экрана; скругления — по часовой стрелке от левого верхнего. */
export type GlassShape = { x: number; y: number; width: number; height: number; radius: [number, number, number, number] };

/** Плотнее этого размытия под окном уже не видно. */
const DENSEST = 72;

/** The user's slider values remain untouched when toggling blur. */
export function withBlur(_s: Settings, blur: boolean): Partial<Settings> {
  return { blur };
}

/** Temporarily reveal the backdrop, only after it has actually been installed. */
export const effectiveGlassOpacity = (opacity: number, painted: boolean) => painted ? Math.min(opacity, DENSEST) : opacity;

/** Может ли Windows размывать; `null`, пока неизвестно. */
export function useGlassReady(): boolean | null {
  const [ready, setReady] = useState<boolean | null>(linux ? false : null);
  useEffect(() => {
    if (linux) return;
    let revision = 0;
    const ask = () => {
      const id = ++revision;
      void call("glass_ready").then((r) => { if (id === revision) setReady(Boolean(r)); }, () => { if (id === revision) setReady(false); });
    };
    const stop = subscribe("glass", ask, ask);
    return () => { revision++; stop(); };
  }, []);
  return ready;
}

/** Capability is not proof of a functioning native backdrop. Use translucent
 * colors only after successful native setup, and go back on any failure. */
export function useGlass(settings: Settings) {
  const ready = useGlassReady();
  const requested = settings.blur && ready === true;
  const [present, setPresent] = useState(false);
  const [putGlass] = useState(() => glassSender(
    (shapes, fill) => call("glass_set", { shapes, fill }), setPresent,
  ));
  const painted = requested && present;
  useLayoutEffect(() => {
    document.documentElement.toggleAttribute("data-blur", painted);
    return () => document.documentElement.removeAttribute("data-blur");
  }, [painted]);
  useEffect(() => {
    if (!requested) putGlass([], 1);
  }, [requested, putGlass]);
  useEffect(() => () => putGlass([], 1), [putGlass]);
  return { requested, painted, putGlass };
}

/** Обычное окно: слой под всей страницей. */
export function useGlassWindow(settings: Settings): void {
  const { requested, putGlass } = useGlass(settings);
  useEffect(() => putGlass([], 1, requested), [requested, putGlass]);
}

/** Serialize native updates and collapse queued geometry to the newest desired
 * state. Retry boundedly on failure, not at every animation frame; closing or
 * toggling the effect invalidates the old retry immediately. */
export function glassSender(send: (shapes: GlassShape[], fill: boolean) => Promise<unknown>,
  painted: (on: boolean) => void = () => {}, report: (error: unknown) => void = console.error) {
  type Request = { shapes: GlassShape[]; fill: boolean; key: string; active: boolean };
  const request = (shapes: GlassShape[], fill: boolean): Request => ({ shapes, fill,
    key: JSON.stringify([fill, shapes]), active: fill || shapes.length > 0 });
  let desired = request([], false);
  let acknowledged: string | null = desired.key;
  let busy = false;
  let retry: ReturnType<typeof setTimeout> | undefined;
  let failures = 0;
  let generation = 0;
  const drain = async () => {
    if (busy || retry !== undefined || failures >= 3 || acknowledged === desired.key) return;
    busy = true;
    try {
      while (acknowledged !== desired.key && failures < 3) {
        const next = desired;
        const run = generation;
        try {
          await send(next.shapes, next.fill);
          acknowledged = next.key;
          failures = 0;
          // Do not turn translucency back on after a clear was queued.
          painted(next.active && desired.active);
        } catch (error) {
          acknowledged = null;
          painted(false);
          report(error);
          // A newly requested on/off state must not inherit the previous
          // failure budget. Process it immediately instead of an old retry.
          if (run !== generation) continue;
          failures++;
          if (failures < 3) {
            retry = setTimeout(() => { retry = undefined; void drain(); }, 180 * failures);
          }
          break;
        }
      }
    } finally { busy = false; }
  };
  return (shapes: GlassShape[], scale: number, fill = false) => {
    const px = (v: number) => Math.round(v * scale);
    const next = request(shapes.map((s) => ({
      x: px(s.x), y: px(s.y), width: px(s.x + s.width) - px(s.x), height: px(s.y + s.height) - px(s.y),
      radius: s.radius.map(px) as GlassShape["radius"],
    })).filter((s) => s.width >= 1 && s.height >= 1), fill);
    if (next.key === desired.key) return;
    if (next.active !== desired.active || next.fill !== desired.fill) {
      generation++;
      failures = 0;
      if (retry !== undefined) clearTimeout(retry);
      retry = undefined;
    }
    desired = next;
    if (!desired.active) painted(false);
    void drain();
  };
}

/** Скругление в точках: проценты пересчитываются, а больше половины стороны не бывает. */
export function corner(value: string, width: number, height: number): number {
  const least = Math.min(width, height);
  const size = parseFloat(value) || 0;
  return Math.min(value.trim().split(" ")[0].endsWith("%") ? (size / 100) * least : size, least / 2);
}

export function radiusOf(el: HTMLElement): GlassShape["radius"] {
  const s = getComputedStyle(el);
  return [s.borderTopLeftRadius, s.borderTopRightRadius, s.borderBottomRightRadius, s.borderBottomLeftRadius]
    .map((v) => corner(v, el.offsetWidth, el.offsetHeight)) as GlassShape["radius"];
}

/** Clip an underlay to the visible portion of its pane. Keeping the original
 * corner radius (bounded by the remaining extent) is deliberately conservative
 * when a scroll viewport cuts through a rounded corner. */
export function clipGlassShape(shape: GlassShape, bounds: Pick<GlassShape, "x" | "y" | "width" | "height">): GlassShape | null {
  const x = Math.max(shape.x, bounds.x), y = Math.max(shape.y, bounds.y);
  const width = Math.min(shape.x + shape.width, bounds.x + bounds.width) - x;
  const height = Math.min(shape.y + shape.height, bounds.y + bounds.height) - y;
  if (width <= 0 || height <= 0) return null;
  const radius = shape.radius.map((r) => Math.min(r, width / 2, height / 2)) as GlassShape["radius"];
  return { x, y, width, height, radius };
}

/** Actual CSS clipping matters for the narrow, scrollable Start layout. The
 * backdrop is native and otherwise would paint behind the footer or offscreen. */
export function visibleGlassShape(el: HTMLElement): GlassShape | null {
  const { x, y, width, height } = el.getBoundingClientRect();
  let shape = clipGlassShape({ x, y, width, height, radius: radiusOf(el) }, { x: 0, y: 0, width: window.innerWidth, height: window.innerHeight });
  for (let ancestor = el.parentElement; shape && ancestor; ancestor = ancestor.parentElement) {
    // The viewport has already been intersected above. A fixed-position app
    // can legitimately live inside a zero-height html/body.
    if (ancestor === document.body || ancestor === document.documentElement) break;
    const css = getComputedStyle(ancestor);
    const clipX = css.overflowX !== "visible", clipY = css.overflowY !== "visible";
    if (!clipX && !clipY) {
      if (css.position === "fixed") break;
      continue;
    }
    const rect = ancestor.getBoundingClientRect();
    const sx = ancestor.offsetWidth ? rect.width / ancestor.offsetWidth : 1;
    const sy = ancestor.offsetHeight ? rect.height / ancestor.offsetHeight : 1;
    shape = clipGlassShape(shape, {
      x: clipX ? rect.x + ancestor.clientLeft * sx : shape.x,
      y: clipY ? rect.y + ancestor.clientTop * sy : shape.y,
      width: clipX ? ancestor.clientWidth * sx : shape.width,
      height: clipY ? ancestor.clientHeight * sy : shape.height,
    });
    if (css.position === "fixed") break;
  }
  return shape;
}
