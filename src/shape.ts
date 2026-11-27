// Контур острова: вогнутые «уши» у кромки экрана и жидкий нижний край.

export type Shape = {
  center: number;
  width: number;
  height: number;
  radius: number;
  /** x курсора и сила притяжения края (в пикселях). */
  pullX: number;
  pull: number;
};

const EAR = 14;
const STEP = 6;

export function islandPath({ center, width, height, radius, pullX, pull }: Shape): string {
  const left = center - width / 2;
  const right = center + width / 2;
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
