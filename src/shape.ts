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
};

const EAR = 14;
const STEP = 6;

/** Отступ капсулы от края экрана. */
export const CAPSULE_GAP = 6;

export function islandPath({ center, width, height, radius, pullX, pull, capsule }: Shape): string {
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
    d += ` L ${x.toFixed(1)} ${(height + bulge * envelope).toFixed(2)}`;
  }

  d += ` L ${to} ${height} Q ${right} ${height} ${right} ${height - r}`;
  d += ` L ${right} ${EAR} Q ${right} 0 ${right + EAR} 0 Z`;
  return d;
}
