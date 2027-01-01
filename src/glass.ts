// Размытый фон окон. Размывает сама Windows, а окно сообщает ей свою форму.
import { useEffect, useState } from "react";
import { call, subscribe } from "./bridge";
import { linux } from "./platform";
import type { Settings } from "./settings";

/** Прямоугольник в пикселях экрана; скругления — по часовой стрелке от левого верхнего. */
export type GlassShape = { x: number; y: number; width: number; height: number; radius: [number, number, number, number] };

/** Плотнее этого размытия под окном уже не видно. */
const DENSEST = 72;

/** Включая размытие, делает плотные окна прозрачнее, иначе его не разглядеть. Выключая — возвращает. */
export function withBlur(s: Settings, blur: boolean): Partial<Settings> {
  const next = (now: number, usual: number) => (blur ? Math.min(now, DENSEST) : now === DENSEST ? usual : now);
  return {
    blur,
    opacityClosed: next(s.opacityClosed, 100),
    opacityOpen: next(s.opacityOpen, 100),
    dock: { ...s.dock, opacity: next(s.dock.opacity, 88) },
  };
}

/** Может ли Windows размывать; `null`, пока неизвестно. */
export function useGlassReady(): boolean | null {
  const [ready, setReady] = useState<boolean | null>(linux ? false : null);
  useEffect(() => {
    if (linux) return;
    const ask = () => void call("glass_ready").then((r) => setReady(Boolean(r)), () => setReady(false));
    return subscribe("glass", ask, ask);
  }, []);
  return ready;
}

/** Включено ли размытие на деле. От этого же зависят цвета в стилях. */
export function useGlass(settings: Settings): boolean {
  const ready = useGlassReady();
  const on = settings.blur && ready === true;
  useEffect(() => {
    document.documentElement.toggleAttribute("data-blur", on);
  }, [on]);
  return on;
}

/** Обычное окно: слой под всей страницей. */
export function useGlassWindow(settings: Settings): void {
  const on = useGlass(settings);
  useEffect(() => {
    if (on) void call("glass_set", { shapes: [], fill: true }).catch(console.error);
    return () => {
      if (on) void call("glass_set", { shapes: [], fill: false }).catch(console.error);
    };
  }, [on]);
}

/** Шлёт форму по одной: пока Windows занята прошлой, запоминается только последняя. */
export function glassSender(send: (shapes: GlassShape[]) => Promise<unknown>) {
  let sent = "[]";
  let wanted: GlassShape[] | null = null;
  let busy = false;
  const drain = async () => {
    if (busy) return;
    busy = true;
    while (wanted) {
      const shapes = wanted;
      wanted = null;
      await send(shapes).catch(console.error);
    }
    busy = false;
  };
  return (shapes: GlassShape[], scale: number) => {
    const px = (v: number) => Math.round(v * scale);
    const next = shapes.map((s) => ({
      x: px(s.x), y: px(s.y), width: px(s.x + s.width) - px(s.x), height: px(s.y + s.height) - px(s.y),
      radius: s.radius.map(px) as GlassShape["radius"],
    }));
    const key = JSON.stringify(next);
    if (key === sent) return;
    sent = key;
    wanted = next;
    void drain();
  };
}

export const sendGlass = () => glassSender((shapes) => call("glass_set", { shapes, fill: false }));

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
