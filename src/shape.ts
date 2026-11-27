// Контур острова: вогнутые «уши» у кромки экрана и жидкий нижний край.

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
  /** Спектр звука: низкие слева, высокие справа, 0..1. */
  bands?: number[];
  /** Фаза собственной ряби жидкого острова; без неё край спокоен. */
  wave?: number;
};

const EAR = 14;
const STEP = 6;

/** Отступ капсулы от края экрана. */
export const CAPSULE_GAP = 6;

export function islandPath({ center, width, height, radius, pullX, pull, capsule, bands, wave: phase }: Shape): string {
  const left = center - width / 2;
  const right = center + width / 2;
  if (capsule) {
    const r = Math.min(radius, height / 2, width / 2);
    const top = CAPSULE_GAP;
    const bottom = top + height;
    return (
      `M ${left + r} ${top} L ${right - r} ${top} Q ${right} ${top} ${right} ${top + r}` +
      ` L ${right} ${bottom - r} Q ${right} ${bottom} ${right - r} ${bottom}` +
      ` L ${left + r} ${bottom} Q ${left} ${bottom} ${left} ${bottom - r}` +
      ` L ${left} ${top + r} Q ${left} ${top} ${left + r} ${top} Z`
    );
  }
  const r = Math.min(radius, height - EAR, width / 2);
  const from = left + r;
  const to = right - r;

  let d = `M ${left - EAR} 0 Q ${left} 0 ${left} ${EAR}`;
  d += ` L ${left} ${height - r} Q ${left} ${height} ${from} ${height}`;

  for (let x = from + STEP; x < to; x += STEP) {
    // На концах прогиб гаснет, чтобы край сходился с углами без ступенек.
    const envelope = Math.sin((Math.PI * (x - from)) / (to - from));
    const bulge = pull * Math.exp(-(((x - pullX) / 34) ** 2));
    let wave = phase === undefined ? 0 : (Math.sin(x / 14 + phase) + Math.sin(x / 31 - phase * 0.7)) * 0.9;
    if (bands?.length) {
      const place = ((x - from) / (to - from)) * (bands.length - 1);
      const i = Math.floor(place);
      const level = bands[i] + ((bands[i + 1] ?? bands[i]) - bands[i]) * (place - i);
      wave += level * 12;
    }
    d += ` L ${x.toFixed(1)} ${(height + (bulge + wave) * envelope).toFixed(2)}`;
  }

  d += ` L ${to} ${height} Q ${right} ${height} ${right} ${height - r}`;
  d += ` L ${right} ${EAR} Q ${right} 0 ${right + EAR} 0 Z`;
  return d;
}
