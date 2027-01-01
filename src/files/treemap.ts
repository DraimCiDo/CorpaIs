import { tr } from "../i18n";
// Карта места: раскладка прямоугольников, у которых площадь — размер.
import { join } from "./model";

/** Имя, место папки в списке (-1: сама папка), размер и вид; у папок вид со знаком минус. */
export type Spot = [name: string, above: number, size: number, kind: number];
export type SpaceMap = { id: number; spots: Spot[]; part: boolean };
export type Rect = { x: number; y: number; w: number; h: number };
export type Tile = Rect & { spot: number; titled: boolean; /** Мелочь этой папки, которую не показать по отдельности. */ rest: boolean };

const GAP = 2;
export const TITLE = 18;
/** Меньше уже не разглядеть и не попасть. */
const LEAST = 5;

/** Места для размеров по убыванию, каждое поближе к квадрату (Bruls, Huizing, van Wijk). `whole` — чему равна вся площадь. */
export function squares(sizes: number[], whole: number, room: Rect): { places: Rect[]; left: Rect } {
  const places: Rect[] = [];
  let r = room;
  let left = Math.max(whole, sizes.reduce((a, b) => a + b, 0), 1);
  let at = 0;
  while (at < sizes.length && r.w > 0.5 && r.h > 0.5) {
    const short = Math.min(r.w, r.h);
    const area = r.w * r.h;
    const of = (size: number) => (size / left) * area;
    const worst = (sum: number, max: number, min: number) => {
      const side = sum / short;
      return Math.max(max / side / side, (side * side) / Math.max(min, 1e-9));
    };
    let n = 1;
    let sum = of(sizes[at]);
    const max = sum;
    for (; at + n < sizes.length; n++) {
      const next = of(sizes[at + n]);
      if (worst(sum + next, max, next) > worst(sum, max, of(sizes[at + n - 1]))) break;
      sum += next;
    }
    const side = sum / short;
    let along = 0;
    let taken = 0;
    for (const size of sizes.slice(at, at + n)) {
      const len = of(size) / Math.max(side, 1e-6);
      places.push(r.w >= r.h ? { x: r.x, y: r.y + along, w: side, h: len } : { x: r.x + along, y: r.y, w: len, h: side });
      along += len;
      taken += size;
    }
    left -= taken;
    r = r.w >= r.h ? { ...r, x: r.x + side, w: r.w - side } : { ...r, y: r.y + side, h: r.h - side };
    at += n;
  }
  while (places.length < sizes.length) places.push({ ...r, w: 0, h: 0 });
  return { places, left: r };
}

/** Что лежит прямо в каждой папке, большее вперёд. */
export function insides(spots: Spot[]): number[][] {
  const inside: number[][] = spots.map(() => []);
  spots.forEach((s, i) => s[1] >= 0 && inside[s[1]].push(i));
  for (const all of inside) all.sort((a, b) => spots[b][2] - spots[a][2]);
  return inside;
}

/** Прямоугольники в порядке рисования: папка раньше того, что в ней. */
export function tiles(spots: Spot[], inside: number[][], root: number, room: Rect): Tile[] {
  const done: Tile[] = [];
  const lay = (i: number, r: Rect) => {
    const { places, left } = squares(inside[i].map((c) => spots[c][2]), spots[i][2], r);
    if (left.w - GAP >= GAP && left.h - GAP >= GAP) done.push({ ...left, w: left.w - GAP, h: left.h - GAP, spot: i, titled: false, rest: true });
    inside[i].forEach((c, n) => {
      const t = { ...places[n], w: places[n].w - GAP, h: places[n].h - GAP };
      if (t.w < LEAST || t.h < LEAST) return;
      const dir = spots[c][3] < 0;
      const titled = dir && t.w > 56 && t.h > TITLE + 14;
      done.push({ ...t, spot: c, titled, rest: false });
      if (!dir) return;
      const top = titled ? TITLE : GAP;
      const within = { x: t.x + GAP + 1, y: t.y + top, w: t.w - 2 * GAP, h: t.h - top - GAP + 1 };
      if (within.w > LEAST && within.h > LEAST) lay(c, within);
    });
  };
  if (spots[root]?.[2] > 0) lay(root, room);
  return done;
}

/** Самый верхний прямоугольник под указателем. */
export function hit(all: Tile[], x: number, y: number): Tile | undefined {
  for (let i = all.length - 1; i >= 0; i--) {
    const t = all[i];
    if (x >= t.x && y >= t.y && x < t.x + t.w && y < t.y + t.h) return t;
  }
}

export function pathOf(spots: Spot[], i: number, top: string): string {
  const [name, above] = spots[i];
  return above < 0 ? top : join(pathOf(spots, above, top), name);
}

/** Без удалённого: папки над ним становятся меньше. */
export function without(spots: Spot[], top: string, gone: ReadonlySet<string>): Spot[] {
  const paths = spots.map((_, i) => pathOf(spots, i, top));
  const sizes = spots.map((s) => s[2]);
  const place: number[] = [];
  const left: number[] = [];
  spots.forEach(([, above], i) => {
    const dead = above >= 0 && (place[above] < 0 || gone.has(paths[i]));
    if (dead && place[above] >= 0) for (let a = above; a >= 0; a = spots[a][1]) sizes[a] = Math.max(0, sizes[a] - spots[i][2]);
    place.push(dead ? -1 : left.push(i) - 1);
  });
  return left.map((i) => [spots[i][0], spots[i][1] < 0 ? -1 : place[spots[i][1]], sizes[i], spots[i][3]]);
}

/** Виды — по порядку из программы, начиная с единицы. Цвет закреплён за видом. */
export const KINDS: { name: string; colour: string }[] = [
  { get name() { return tr("Папки", "Folders"); }, colour: "#8a8a8a" },
  { get name() { return tr("Картинки", "Pictures"); }, colour: "#00a888" },
  { get name() { return tr("Видео", "Videos"); }, colour: "#338ced" },
  { get name() { return tr("Музыка", "Music"); }, colour: "#e24d8b" },
  { get name() { return tr("Документы", "Documents"); }, colour: "#d28e05" },
  { get name() { return tr("Архивы", "Archives"); }, colour: "#9887ef" },
  { get name() { return tr("Программы", "Apps"); }, colour: "#e76624" },
  { get name() { return tr("Код", "Code"); }, colour: "#0aac23" },
  { get name() { return tr("Данные", "Data"); }, colour: "#7f97b0" },
  { get name() { return tr("Прочее", "Other"); }, colour: "#8a8a8a" },
];
