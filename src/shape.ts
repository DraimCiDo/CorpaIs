// Контур острова: вогнутые «уши» у кромки экрана и жидкий нижний край.

import { spikeDepth, spikePoints, type Spikes } from "./wave";

export type Shape = {
  center: number;
  width: number;
  height: number;
  radius: number;
  /** «capsule»: не вырез от края, а отдельная пилюля под ним. */
  capsule?: boolean;
  /** x курсора и сила притяжения края (в пикселях). */
  pullX: number;
  pull: number;
  /** Шипы под музыку на нижнем крае. */
  spikes?: Spikes;
  /** Фаза собственной ряби жидкого острова; без неё край спокоен. */
  wave?: number;
};

const EAR = 14;
const STEP = 6;

/** Отступ капсулы от края экрана. */
export const CAPSULE_GAP = 6;

export function islandPath({ center, width, height, radius, pullX, pull, capsule, spikes, wave: phase }: Shape): string {
  const left = center - width / 2;
  const right = center + width / 2;
  // Тот же отрезок, что и у цветной линии, чтобы она лежала точно по краю.
  const spikeFrom = left + radius;
  const spikeTo = right - radius;
  const depth = (x: number) => (spikes ? spikeDepth(x, spikeFrom, spikeTo, spikes) : 0);
  if (capsule) {
    const r = Math.min(radius, height / 2, width / 2);
    const top = CAPSULE_GAP;
    const bottom = top + height;
    return (
      `M ${left + r} ${top} L ${right - r} ${top} Q ${right} ${top} ${right} ${top + r}` +
      ` L ${right} ${bottom - r} Q ${right} ${bottom} ${right - r} ${bottom}` +
      (spikes
        ? spikePoints(left + r, right - r).reverse().map((x) => ` L ${x.toFixed(1)} ${(bottom + depth(x)).toFixed(2)}`).join("")
        : "") +
      ` L ${left + r} ${bottom} Q ${left} ${bottom} ${left} ${bottom - r}` +
      ` L ${left} ${top + r} Q ${left} ${top} ${left + r} ${top} Z`
    );
  }
  const r = Math.min(radius, height - EAR, width / 2);
  const from = left + r;
  const to = right - r;

  let d = `M ${left - EAR} 0 Q ${left} 0 ${left} ${EAR}`;
  d += ` L ${left} ${height - r} Q ${left} ${height} ${from} ${height}`;

  // Под шипы точки берутся чаще: иначе острия притупятся.
  const points = spikes
    ? spikePoints(from, to)
    : Array.from({ length: Math.max(0, Math.ceil((to - from) / STEP) - 1) }, (_, i) => from + (i + 1) * STEP);
  for (const x of points) {
    if (x <= from || x >= to) continue;
    // На концах прогиб гаснет, чтобы край сходился с углами без ступенек.
    const envelope = Math.sin((Math.PI * (x - from)) / (to - from));
    const bulge = pull * Math.exp(-(((x - pullX) / 34) ** 2));
    const ripple = phase === undefined ? 0 : (Math.sin(x / 14 + phase) + Math.sin(x / 31 - phase * 0.7)) * 0.9;
    d += ` L ${x.toFixed(1)} ${(height + (bulge + ripple) * envelope + depth(x)).toFixed(2)}`;
  }

  d += ` L ${to} ${height} Q ${right} ${height} ${right} ${height - r}`;
  d += ` L ${right} ${EAR} Q ${right} 0 ${right + EAR} 0 Z`;
  return d;
}
