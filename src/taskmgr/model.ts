import { tr, language } from "../i18n";
// Чем заняты процессы и железо: сведения для окна диспетчера и их порядок.
import type { Load, Task } from "../bridge";
import { bytes } from "../format";

export type Proc = {
  /** Номер и время создания: один номер со временем достаётся другому процессу. */
  id: string;
  pid: number;
  parent: string | null;
  cpu: number;
  memory: number;
  io: number;
  gpu: number;
  admin: boolean;
  paused: boolean;
  threads: number;
  handles: number;
  leak: [what: "memory" | "handles", from: number, to: number] | null;
};
export type App = {
  key: string;
  name: string;
  path: string;
  kind: Task["kind"];
  vital: boolean;
  cpu: number;
  memory: number;
  io: number;
  gpu: number;
  procs: Proc[];
};
export type DiskNow = { part: string; letters: string; busy: number; read: number; write: number; wait: number; queue: number };
export type NetNow = { part: string; name: string; wifi: boolean; down: number; up: number; received: number; sent: number };
export type CardNow = {
  part: string;
  busy: number;
  own: number;
  shared: number;
  engines: [name: string, busy: number][];
  celsius: number | null;
  fan: number | null;
  power: number | null;
};
export type Totals = {
  cpu: number;
  cores: number[];
  gpu: number | null;
  mhz: number | null;
  uptime: number;
  read: number;
  write: number;
  down: number;
  up: number;
  processes: number;
  threads: number;
  handles: number;
  memory: {
    used: number; total: number; cached: number; committed: number; limit: number; paged: number; fixed: number;
    compressed: number; pageFile: [used: number, size: number];
    modified: number | null; standby: number | null; free: number | null;
  };
  warmth: number | null;
  slowed: boolean | null;
  watts: number | null;
  disks: DiskNow[];
  nets: NetNow[];
  cards: CardNow[];
};
export type View = { totals: Totals; apps: App[] };
export type Fact = { name: string; value: string; wide?: boolean };
export type About = { cpu: string; logical: number; facts: Record<string, Fact[]>; cards: { part: string; name: string; own: number; shared: number }[] };
export type Priority = "idle" | "below" | "normal" | "above" | "high";
export type Details = { command: string | null; user: string | null; priority: Priority | null; efficient: boolean; cores: [own: string, all: string] | null; signed: string };
export type Threads = { threads: { id: number; cpu: number; priority: number; state: string; from: string | null }[]; modules: string[] | null };
export type StartupEntry = { place: string; mine: boolean; name: string; title: string; program: string; missing: boolean; command: string; on: boolean };
export type Service = { name: string; title: string; state: "running" | "stopped" | "between"; pid: number; start: string; needed: boolean };
export type Scheduled = { name: string; path: string; windows: boolean; on: boolean; runs: boolean; last: number | null; next: number | null; result: number; program: string | null };
export type Socket = { tcp: boolean; local: string; remote: string | null; state: "listening" | "connected" | "passing" | "open"; pid: number; name: string; path: string };
export type DiskInfo = { number: number; name: string; kind: string; size: number; rooms: [letter: string, free: number, all: number][]; failing: boolean; left: number | null; celsius: number | null; state: string; about: string };
export type Holder = { id: string; pid: number; name: string; path: string; vital: boolean; files: string[] };

export type Act =
  | { what: "end"; ids: string[]; force: boolean }
  | { what: "pause"; ids: string[]; on: boolean }
  | { what: "priority"; id: string; priority: Priority }
  | { what: "efficient"; id: string; on: boolean }
  | { what: "cores"; id: string; cores: string }
  | { what: "startup"; place: string; name: string; on: boolean }
  | { what: "service"; name: string; run: "start" | "stop" | "restart" }
  | { what: "serviceStart"; name: string; start: string }
  | { what: "task"; path: string; on: boolean }
  | { what: "runTask"; path: string }
  | { what: "cut"; local: string; remote: string };

export type Column = "name" | "cpu" | "memory" | "io" | "gpu";
export type Sort = { by: Column; down: boolean };

/** Сначала самое нужное: числа с большего, имена с начала. */
export const sortBy = (now: Sort, by: Column): Sort => ({ by, down: now.by === by ? !now.down : by !== "name" });

type Amounts = { name: string; cpu: number; memory: number; io: number; gpu: number };
const compare = ({ by, down }: Sort) => (a: Amounts, b: Amounts) => {
  const order = by === "name" ? 0 : a[by] - b[by];
  return (down ? -order : order) || (by === "name" && down ? -1 : 1) * a.name.localeCompare(b.name, language()) || b.memory - a.memory;
};

const plain = (text: string) => text.toLowerCase().replaceAll("ё", "е");
const fits = (app: App, wanted: string) => plain(app.name).includes(wanted) || plain(app.path).includes(wanted);

/** Программы, где нашлось слово или номер процесса. */
export function pickApps(apps: App[], query: string, sort: Sort): App[] {
  const wanted = plain(query.trim());
  return apps
    .filter((a) => !wanted || fits(a, wanted) || a.procs.some((p) => String(p.pid) === wanted))
    .sort(compare(sort));
}

const GROUPS = (): [App["kind"], string][] => [["app", tr("Программы", "Apps")], ["background", tr("Работают в фоне", "Background processes")], ["system", "Windows"]];
export const groupApps = (apps: App[]) =>
  GROUPS().map(([id, title]) => ({ id, title, apps: apps.filter((a) => (a.kind || "background") === id) })).filter((g) => g.apps.length);

/** Процесс в дереве: `depth` — насколько он сдвинут вправо. */
export type Branch = { app: App; proc: Proc; depth: number; children: number };

/** Кто кого запустил, сверху вниз. Найденное показывается вместе со всеми, кто его запустил. */
export function treeOf(apps: App[], query: string, sort: Sort, closed: ReadonlySet<string>): Branch[] {
  const wanted = plain(query.trim());
  const all = new Map(apps.flatMap((app) => app.procs.map((proc) => [proc.id, { app, proc }] as const)));
  const children = new Map<string, { app: App; proc: Proc }[]>();
  for (const one of all.values()) {
    const parent = one.proc.parent && all.has(one.proc.parent) ? one.proc.parent : "";
    const list = children.get(parent);
    if (list) list.push(one);
    else children.set(parent, [one]);
  }
  const order = compare(sort);
  const amounts = ({ app, proc }: { app: App; proc: Proc }) => ({ ...proc, name: app.name });
  const walk = (parent: string, depth: number): { rows: Branch[]; found: boolean } => {
    const rows: Branch[] = [];
    let found = false;
    for (const one of (children.get(parent) ?? []).sort((a, b) => order(amounts(a), amounts(b)))) {
      const below = walk(one.proc.id, depth + 1);
      if (wanted && !below.found && !fits(one.app, wanted) && String(one.proc.pid) !== wanted) continue;
      found = true;
      rows.push({ ...one, depth, children: children.get(one.proc.id)?.length ?? 0 });
      if (wanted || !closed.has(one.proc.id)) rows.push(...below.rows);
    }
    return { rows, found };
  };
  return walk("", 0).rows;
}

/** Процесс и все, кого он запустил, и те, кого запустили они. */
export function family(apps: App[], root: string): string[] {
  const procs = apps.flatMap((a) => a.procs);
  const found = [root];
  for (const id of found) found.push(...procs.filter((p) => p.parent === id && !found.includes(p.id)).map((p) => p.id));
  return found;
}

/** Насколько подкрасить клетку, 0–1: корень делает заметным и небольшое. */
export const heat = (value: number, most: number) => (value > 0 && most > 0 ? Math.min(1, Math.sqrt(value / most)) : 0);

const comma = (value: number, digits: number) => tr(value.toFixed(digits).replace(".", ","), value.toFixed(digits));
export const percent = (v: number) => `${comma(v, v >= 0.05 && v < 9.95 ? 1 : 0)} %`;
export const rate = (v: number) => tr(`${bytes(v)}/с`, `${bytes(v)}/s`);
export const ghz = (mhz: number) => tr(`${comma(mhz / 1000, 2)} ГГц`, `${comma(mhz / 1000, 2)} GHz`);

/** «4 мин», «3 ч 12 мин», «2 дн 4 ч». */
export function duration(seconds: number): string {
  const [days, hours, minutes] = [Math.floor(seconds / 86400), Math.floor(seconds / 3600) % 24, Math.floor(seconds / 60) % 60];
  return days ? tr(`${days} дн ${hours} ч`, `${days} d ${hours} h`) : hours ? tr(`${hours} ч ${minutes} мин`, `${hours} h ${minutes} min`) : tr(`${minutes} мин`, `${minutes} min`);
}

/** Время планировщика: минуты с 1970 года по часам на стене. */
export const wallTime = (minutes: number | null) =>
  minutes === null ? "" : new Date(minutes * 60_000).toLocaleString(language(), { timeZone: "UTC", day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" });

/** Круглый верх графика: ничто его не касается. */
export function ceiling(value: number): number {
  let unit = 1024;
  while (unit * 1024 < value * 1.1) unit *= 1024;
  return [1, 2, 5, 10, 20, 50, 100, 200, 500, 1024].map((s) => s * unit).find((top) => top >= value * 1.1) ?? value * 1.1;
}

/** Ядра в маске: бит на каждое. */
export const coresOf = (mask: string): number[] => {
  const bits = BigInt(mask);
  return Array.from({ length: 64 }, (_, i) => i).filter((i) => (bits >> BigInt(i)) & 1n);
};
export const maskOf = (cores: number[]): string => cores.reduce((mask, i) => mask | (1n << BigInt(i)), 0n).toString();

export const LEAK = ([what, from, to]: NonNullable<Proc["leak"]>) =>
  what === "memory"
    ? tr(`Память только растёт: с ${bytes(from)} до ${bytes(to)} за десять минут. Похоже на утечку`, `Memory keeps growing: from ${bytes(from)} to ${bytes(to)} in ten minutes. Possible leak`)
    : tr(`Открывает всё больше дескрипторов: с ${from} до ${to} за десять минут. Похоже на утечку`, `Handle count keeps growing: from ${from} to ${to} in ten minutes. Possible leak`);

/** В Linux сведения собираются из того же, что и в пилюле. */
export function fromTasks(tasks: Task[], load: Load): View {
  const apps = tasks.map((t): App => ({
    key: t.path || t.name, name: t.name, path: t.path, kind: t.kind, vital: t.vital, cpu: t.cpu, memory: t.memory, io: 0, gpu: 0,
    procs: t.members.map((m): Proc => ({
      id: `${m.pid}:${m.name}`, pid: m.pid, parent: null, cpu: t.cpu / t.members.length, memory: t.memory / t.members.length,
      io: 0, gpu: 0, admin: false, paused: false, threads: 0, handles: 0, leak: null,
    })),
  }));
  return {
    apps,
    totals: {
      cpu: load.cpu, cores: [], gpu: load.gpu ?? null, mhz: null, uptime: 0, read: 0, write: 0, down: load.down, up: load.up,
      processes: apps.reduce((n, a) => n + a.procs.length, 0), threads: 0, handles: 0,
      // Здесь известна только доля.
      memory: { used: load.memory, total: 100, cached: 0, committed: 0, limit: 0, paged: 0, fixed: 0, compressed: 0, pageFile: [0, 0], modified: null, standby: null, free: null },
      warmth: null, slowed: null, watts: null, disks: [], cards: [],
      nets: [{ part: "net:0", name: tr("Сеть", "Network"), wifi: false, down: load.down, up: load.up, received: 0, sent: 0 }],
    },
  };
}
