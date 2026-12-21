const PALETTE: Record<string, string> = {
  _: "currentColor", "0": "var(--bg, #000)", M: "var(--tone)", m: "color-mix(in srgb, var(--tone) 65%, #000)",
  a: "var(--accent)", q: "color-mix(in srgb, var(--accent) 65%, #000)", Q: "color-mix(in srgb, var(--accent) 45%, #fff)",
  K: "#1a1420", W: "#ffffff", L: "#ccd3e4", G: "#98a2ba", D: "#626b84", S: "#3d455c", k: "#141b2b", e: "#24407e",
  R: "#f0483e", r: "#a8262c", O: "#f7953b", o: "#c2602a", Y: "#ffd65a", y: "#d99a2b", C: "#ffe9cf", T: "#d9b27c",
  B: "#8f5a34", b: "#5a3722", E: "#a9713f", J: "#cf8c45", j: "#9a5c28", F: "#f5c09a", f: "#d99468", i: "#e5d29b",
  Z: "#a58468", z: "#6f5340", c: "#d9704a", d: "#9c4630", X: "#ff7a6b", x: "#c94a55",
  N: "#4cd08a", n: "#2a8f5c", U: "#5ad1ff", u: "#2d7fd6", A: "#7f95ff", P: "#ff8fb0", p: "#d9547f",
  V: "#c79bff", v: "#8a5bd6", I: "#eadcff", H: "#5ef2c2", h: "#2f8f78",
};

const ICONS: Record<string, string> = {
  note: "..M./..MM/..M./MMM./MMM.",
  heart: ".P.P./PPPPP/.PPP./..P..",
  star: "..Y../YYYYY/.YYY./.Y.Y.",
  bang: "MM/MM/MM/../MM",
  ask: "MMM/..M/.MM/.../.M.",
  sheet: "WWWL./WWWLL/WAAAW/WWWWW/WAAAW/WWWWW",
  z: "LLLL/..L./.L../LLLL",
  spark: ".Y./YWY/.Y.",
};

type Paths = [color: string, d: string][];
const cache = new Map<string, Paths>();

function toPaths(cells: [color: string, x: number, y: number, w: number, h: number][]): Paths {
  const found = new Map<string, string>();
  for (const [color, x, y, w, h] of cells) {
    if (!(color in PALETTE)) throw new Error(`Нет цвета ${color}`);
    found.set(color, `${found.get(color) ?? ""}M${x} ${y}h${w}v${h}h${-w}z`);
  }
  return [...found];
}

function gridCells(rows: string[], left: number, top: number) {
  return rows.flatMap((row, y) =>
    [...row.matchAll(/([^.])\1*/g)].map((run) => [run[1], left + run.index, top + y, run[0].length, 1] as [string, number, number, number, number]),
  );
}

function parseGrid(text: string): Paths {
  const [first, ...rest] = text.trim().split("\n").map((row) => row.trim());
  const [left, top] = first.slice(1).split(",").map(Number);
  return toPaths(gridCells(rest, left, top));
}

function parseItems(text: string): Paths[] {
  return text.split(",").map((item) => {
    const [name, ...numbers] = item.trim().split(/\s+/);
    const [x, y, w = 1, h = 1] = numbers.map(Number);
    if ([x, y, w, h].some((n) => !Number.isInteger(n))) throw new Error(`Неверный пиксель: ${item}`);
    if (!name.startsWith("*")) return toPaths([[name, x, y, w, h]]);
    const icon = ICONS[name.slice(1)];
    if (!icon) throw new Error(`Нет значка ${name}`);
    return toPaths(gridCells(icon.split("/"), x, y));
  });
}

function cached(key: string, build: () => Paths): Paths {
  let paths = cache.get(key);
  if (!paths) cache.set(key, (paths = build()));
  return paths;
}

const Fill = ({ paths, motion }: { paths: Paths; motion?: string }) => (
  <g className={motion || undefined}>
    {paths.map(([color, d], i) => <path key={i} d={d} fill={PALETTE[color]} />)}
  </g>
);

export const Grid = ({ text, motion }: { text: string; motion?: string }) => (
  <Fill paths={cached(text, () => parseGrid(text))} motion={motion} />
);

export const Items = ({ text, motion }: { text: string; motion?: string }) => (
  <Fill paths={cached(text, () => parseItems(text).flat())} motion={motion} />
);

export const mirror = (text: string) => {
  const [first, ...rest] = text.trim().split("\n").map((row) => row.trim());
  return [first, ...rest.map((row) => [...row].reverse().join(""))].join("\n");
};

export const recolor = (text: string, colors: Record<string, string>) => {
  const [first, ...rest] = text.trim().split("\n");
  return [first, ...rest.map((row) => [...row].map((c) => colors[c] ?? c).join(""))].join("\n");
};
