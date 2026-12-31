export type Diff = { name: string; on: 0 | 1; what: "folder" | "new" | "newer" | "both" | "look" | "gone" | "odd"; size: number };
export type Compared = { rows: Diff[]; cut: boolean; known: boolean };
export type Couple = { id: string; paths: [string, string]; last: number };
export type Synced = { ask: number | null; came: [number, number]; went: [number, number]; both: number; troubles: [name: string, why: string][]; more: number; again: boolean; stopped: boolean };

/** Чем закончилась синхронизация, одной строкой. */
export function told(s: Synced): string {
  const parts = [
    s.came[1] && `вправо скопировано: ${s.came[1]}`,
    s.came[0] && `влево скопировано: ${s.came[0]}`,
    s.went[0] + s.went[1] && `убрано: ${s.went[0] + s.went[1]}`,
    s.both && `оставлены обе версии: ${s.both}`,
    s.troubles.length && `не вышло: ${s.troubles.length + s.more}`,
  ].filter(Boolean);
  const text = parts.join(", ");
  const begin = s.stopped ? "Остановлено" : s.troubles.length ? "Готово не всё" : "Готово";
  return `${begin}${text ? `: ${text}` : ""}${s.again ? ". Часть файлов менялась на ходу — повторите" : ""}`;
}
