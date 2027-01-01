import { tr, language } from "../i18n";
// История нагрузки: что занимала каждая программа в последние 30 дней.
import { bytes } from "../format";
import { ceiling } from "./model";

export const DAYS = 30;
export type By = "cpu" | "io" | "net";
type Used = [app: number, cpu: number, io: number];
/** Дни идут от старого к сегодняшнему; `today` — номер дня с 1970 года. */
export type History = { apps: { key: string; name: string; path: string }[]; days: Used[][]; today: number; since: number; processors: number };
/** Сеть по программам считает Windows; `day` — за какой день, `null` — за все. */
export type Net = { day: number | null; apps: { key: string; name: string; bytes: number }[]; days: number[] };
export type Row = { key: string; name: string; path: string; cpu: number; io: number; net: number };

/** Строки за выбранный день или за все дни. Сеть приходит позже и добавляет своих. */
export function rowsOf(history: History, net: Net | null, day: number | null): Row[] {
  const rows = new Map<string, Row>();
  const row = (key: string, name: string, path: string) => {
    const known = rows.get(key) ?? { key, name, path, cpu: 0, io: 0, net: 0 };
    rows.set(key, known);
    return known;
  };
  for (const [app, cpu, io] of day === null ? history.days.flat() : (history.days[day] ?? [])) {
    const { key, name, path } = history.apps[app];
    const one = row(key, name, path);
    one.cpu += cpu;
    one.io += io;
  }
  if (net?.day === day) for (const a of net.apps) row(a.key, a.name, a.key.includes(":\\") ? a.key : "").net += a.bytes;
  return [...rows.values()];
}

/** Те, кому есть что показать в столбце, с большего. */
export const topRows = (rows: Row[], by: By, query: string): Row[] => {
  const wanted = query.trim().toLowerCase();
  return rows.filter((r) => r[by] > 0 && (!wanted || r.name.toLowerCase().includes(wanted) || r.key.includes(wanted)))
    .sort((a, b) => b[by] - a[by] || a.name.localeCompare(b.name, language()));
};

/** Столбики графика: все программы или одна. По дням сеть известна только целиком. */
export function barsOf(history: History, net: Net | null, by: By, key: string | null): number[] {
  if (by === "net") return net?.days.length ? net.days : Array(DAYS).fill(0);
  const app = key === null ? -1 : history.apps.findIndex((a) => a.key === key);
  const at = by === "cpu" ? 1 : 2;
  return history.days.map((day) => day.reduce((sum, u) => (key === null || u[0] === app ? sum + u[at] : sum), 0));
}

const HOUR = 3_600_000;
/** Windows складывает работу всех ядер; человеку понятнее, как если бы был занят весь процессор. */
export const spent = (ms: number, processors: number): string => {
  const seconds = ms / processors / 1000;
  if (seconds < 1) return tr("меньше секунды", "less than a second");
  if (seconds < 60) return tr(`${Math.floor(seconds)} с`, `${Math.floor(seconds)} s`);
  const minutes = Math.floor(seconds / 60);
  return minutes < 60 ? tr(`${minutes} мин`, `${minutes} min`) : tr(`${Math.floor(minutes / 60)} ч ${minutes % 60} мин`, `${Math.floor(minutes / 60)} h ${minutes % 60} min`);
};

/** Верх графика. В сутках 24 часа, и четыре из них — шестая часть; одной программе нужна шкала мельче. */
export function topOf(bars: number[], by: By, processors: number, alone: boolean): { top: number; text: string } {
  const most = Math.max(0, ...bars);
  if (by !== "cpu") return { top: ceiling(most), text: bytes(ceiling(most)) };
  const hours = (most * 1.1) / (HOUR * processors);
  const top = hours > 24 ? Math.ceil(hours) : alone ? ([1, 2, 4, 8, 12].find((h) => h >= hours) ?? 24) : 24;
  return { top: top * HOUR * processors, text: tr(`${top} ч`, `${top} h`) };
}

/** Дата столбика по часам на стене. */
export const dateOf = (history: History, day: number): Date => {
  const at = new Date((history.today - DAYS + 1 + day) * 86_400_000);
  return new Date(at.getUTCFullYear(), at.getUTCMonth(), at.getUTCDate());
};
