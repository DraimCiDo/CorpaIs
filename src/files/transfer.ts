// Передача через интернет без самого окна: что пришло из программы и какими словами это сказать.
import { bytes } from "../format";

export type Stage = "starts" | "waits" | "goes" | "looks" | "line" | "done" | "failed";
export type Way = {
  id: number; sends: boolean; name: string; code: string | null; stage: Stage; straight: boolean | null; done: number; total: number;
  speed: number | null; left: number | null; people: number; trouble: string | null; made: string[];
};
export type Rest = { id: string; sends: boolean; name: string; percent: number };
export type Table = { ways: Way[]; rest: Rest[]; into: string | null };

export const isOver = (w: Way) => w.stage === "done" || w.stage === "failed";
/** Пока есть такие, таблицу стоит перечитывать. */
export const isBusy = (w: Way) => !isOver(w) && w.stage !== "waits";

export function lasts(seconds: number): string {
  if (seconds < 60) return "меньше минуты";
  const minutes = Math.round(seconds / 60);
  return minutes < 60 ? `${minutes} мин` : `${Math.floor(minutes / 60)} ч ${minutes % 60} мин`;
}

export function said(w: Way): string {
  if (w.stage === "failed") return w.trouble ?? "Передача прервалась";
  const size = w.total > 0 ? bytes(w.total) : "";
  const now = {
    starts: w.sends ? "Готовлю файлы…" : "Ищу другой компьютер…",
    waits: `Ждёт, пока введут код${size && ` · ${size}`}`,
    looks: "Сверяю то, что уже пришло…",
    line: "Связь прервалась, пробую снова…",
    done: w.sends ? "Получено. Код действует, пока вы его не уберёте" : `Готово${size && ` · ${size}`}`,
    goes: [
      `${bytes(w.done)} из ${bytes(w.total)}`,
      w.speed ? `${bytes(w.speed)}/с` : "",
      w.left !== null && w.speed ? `осталось ${lasts(w.left)}` : "",
      w.people > 1 ? `забирают: ${w.people}` : "",
      w.straight === false ? "через посредника, поэтому медленнее" : "",
    ].filter(Boolean).join(" · "),
  }[w.stage];
  return w.trouble ? `${now} · ${w.trouble}` : now;
}

/** Код узнаётся и среди слов сообщения; точную проверку делает программа. */
export const looksLikeCode = (text: string) => /[0-9a-z](?:[\s–—-]*[0-9a-z]){15}/i.test(text);
