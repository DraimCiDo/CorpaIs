import { tr } from "./islandI18n";
// Экранное время: сводка по дням и подписи.
export type Used = { name: string; path: string; seconds: number };
export type Day = { day: string; programs: Used[] };

export const totalOf = (day?: Day) => day?.programs.reduce((sum, p) => sum + p.seconds, 0) ?? 0;

export function duration(seconds: number): string {
  const minutes = Math.floor(seconds / 60);
  if (minutes < 1) return tr("меньше минуты", "less than a minute");
  const hours = Math.floor(minutes / 60);
  return [hours && tr(`${hours} ч`, `${hours} h`), minutes % 60 && tr(`${minutes % 60} мин`, `${minutes % 60} min`)].filter(Boolean).join(" ");
}

const key = (date: Date) =>
  [date.getFullYear(), String(date.getMonth() + 1).padStart(2, "0"), String(date.getDate()).padStart(2, "0")].join("-");

/** Последние семь дней по порядку; пропущенные — пустые. */
export function lastWeek(days: Day[], today: Date): Day[] {
  return Array.from({ length: 7 }, (_, i) => {
    const day = key(new Date(today.getFullYear(), today.getMonth(), today.getDate() - 6 + i));
    return days.find((d) => d.day === day) ?? { day, programs: [] };
  });
}

/** На сколько процентов больше или меньше, чем накануне. */
export function change(now: number, before: number): string {
  if (before < 600) return "";
  const percent = Math.round((now / before - 1) * 100);
  return percent === 0 ? tr("как вчера", "same as yesterday") : tr(`${Math.abs(percent)} % ${percent > 0 ? tr("больше", "more") : tr("меньше", "less")}, чем вчера`, `${Math.abs(percent)}% ${percent > 0 ? tr("больше", "more") : tr("меньше", "less")} than yesterday`);
}
