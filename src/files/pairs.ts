import { tr } from "../i18n";
export type Diff = { name: string; on: 0 | 1; what: "folder" | "new" | "newer" | "both" | "look" | "gone" | "odd"; size: number };
export type Compared = { rows: Diff[]; cut: boolean; known: boolean };
export type Couple = { id: string; paths: [string, string]; last: number };
export type Synced = { ask: number | null; came: [number, number]; went: [number, number]; both: number; troubles: [name: string, why: string][]; more: number; again: boolean; stopped: boolean };

/** Чем закончилась синхронизация, одной строкой. */
export function told(s: Synced): string {
  const parts = [
    s.came[1] && tr(`вправо скопировано: ${s.came[1]}`, `copied to right: ${s.came[1]}`),
    s.came[0] && tr(`влево скопировано: ${s.came[0]}`, `copied to left: ${s.came[0]}`),
    s.went[0] + s.went[1] && tr(`убрано: ${s.went[0] + s.went[1]}`, `removed: ${s.went[0] + s.went[1]}`),
    s.both && tr(`оставлены обе версии: ${s.both}`, `kept both versions: ${s.both}`),
    s.troubles.length && tr(`не вышло: ${s.troubles.length + s.more}`, `failed: ${s.troubles.length + s.more}`),
  ].filter(Boolean);
  const text = parts.join(", ");
  const begin = s.stopped ? tr("Остановлено", "Stopped") : s.troubles.length ? tr("Готово не всё", "Partially completed") : tr("Готово", "Done");
  return `${begin}${text ? `: ${text}` : ""}${s.again ? tr(". Часть файлов менялась на ходу — повторите", ". Some files changed during the operation — try again") : ""}`;
}
