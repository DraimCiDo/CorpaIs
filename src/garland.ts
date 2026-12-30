// Где висят лампочки гирлянды: по всему краю капсулы или по свободным сторонам выреза.

import type { DockSettings } from "./settings";

export type Lamp = {
  x: number;
  y: number;
  /** Куда смотрит лампочка, градусы: 0 — вниз. */
  angle: number;
  /** На нижнем крае: качается вместе с волной под музыку. */
  hanging: boolean;
};

type Piece = { length: number; at: (d: number) => Lamp };

const line = (x1: number, y1: number, x2: number, y2: number, angle: number, hanging = false): Piece => {
  const length = Math.hypot(x2 - x1, y2 - y1);
  return { length, at: (d) => ({ x: x1 + ((x2 - x1) * d) / length, y: y1 + ((y2 - y1) * d) / length, angle, hanging }) };
};

/** Дуга вокруг (cx, cy); углы в тех же градусах, что у лампочки, против часовой стрелки. */
const arc = (cx: number, cy: number, r: number, from: number): Piece => ({
  length: (Math.PI / 2) * r,
  at: (d) => {
    const angle = from - (d / ((Math.PI / 2) * r)) * 90;
    const a = (angle * Math.PI) / 180;
    return { x: cx - Math.sin(a) * r, y: cy + Math.cos(a) * r, angle, hanging: false };
  },
});

/** Координаты от левого верхнего угла острова. `gap` — отступ капсулы от экрана, 0 у выреза. */
export function garland(width: number, height: number, radius: number, gap: number, step = 15): Lamp[] {
  const r = Math.min(radius, height / 2, width / 2);
  const bottom = gap + height;
  // Слева вниз, по низу, справа вверх.
  const pieces = [
    line(0, gap ? gap + r : 12, 0, bottom - r, 90),
    arc(r, bottom - r, r, 90),
    line(r, bottom, width - r, bottom, 0, true),
    arc(width - r, bottom - r, r, 0),
    line(width, bottom - r, width, gap ? gap + r : 12, -90),
  ];
  if (gap) {
    pieces.push(
      arc(width - r, gap + r, r, -90),
      line(width - r, gap, r, gap, -180),
      arc(r, gap + r, r, -180),
    );
  }
  const total = pieces.reduce((sum, p) => sum + p.length, 0);
  const count = Math.max(2, Math.round(total / step));
  const lamps: Lamp[] = [];
  for (let i = 0; i < count; i++) {
    // У капсулы гирлянда замкнута, у выреза начинается и кончается у края экрана.
    let d = gap ? (total * i) / count : (total * i) / (count - 1);
    let piece = 0;
    while (piece < pieces.length - 1 && d > pieces[piece].length) d -= pieces[piece++].length;
    if (pieces[piece].length > 0) lamps.push(pieces[piece].at(Math.min(d, pieces[piece].length)));
  }
  return lamps;
}

/** Лампочки панели. У прижатой к краю экрана они идут только по свободным сторонам. */
export function dockLamps(width: number, height: number, radius: number, { shape, edge, width: along }: Pick<DockSettings, "shape" | "edge" | "width">): Lamp[] {
  if (shape === "island") return garland(width, height, radius, 1, 22).map((l) => ({ ...l, y: l.y - 1 }));
  const full = along === "full";
  const lamps = garland(width, height, full ? 0 : 16, 0, 22).filter((l) => !full || (l.x > 2 && l.x < width - 2));
  return edge === "top" ? lamps : lamps.map((l) => ({ ...l, y: height - l.y, angle: 180 - l.angle }));
}
