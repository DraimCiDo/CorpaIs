import { tr } from "../i18n";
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
  if (seconds < 60) return tr("меньше минуты", "less than a minute");
  const minutes = Math.round(seconds / 60);
  return minutes < 60 ? tr(`${minutes} мин`, `${minutes} min`) : tr(`${Math.floor(minutes / 60)} ч ${minutes % 60} мин`, `${Math.floor(minutes / 60)} h ${minutes % 60} min`);
}

export function said(w: Way): string {
  if (w.stage === "failed") return w.trouble ?? tr("Передача прервалась", "Transfer interrupted");
  const size = w.total > 0 ? bytes(w.total) : "";
  const now = {
    starts: w.sends ? tr("Готовлю файлы…", "Preparing files…") : tr("Ищу другой компьютер…", "Looking for the other computer…"),
    waits: tr(`Ждёт, пока введут код${size && ` · ${size}`}`, `Waiting for someone to enter the code${size && ` · ${size}`}`),
    looks: tr("Сверяю то, что уже пришло…", "Verifying received data…"),
    line: tr("Связь прервалась, пробую снова…", "Connection interrupted, retrying…"),
    done: w.sends ? tr("Получено. Код действует, пока вы его не уберёте", "Received. The code remains active until you remove it") : tr(`Готово${size && ` · ${size}`}`, `Done${size && ` · ${size}`}`),
    goes: [
      tr(`${bytes(w.done)} из ${bytes(w.total)}`, `${bytes(w.done)} of ${bytes(w.total)}`),
      w.speed ? tr(`${bytes(w.speed)}/с`, `${bytes(w.speed)}/s`) : "",
      w.left !== null && w.speed ? tr(`осталось ${lasts(w.left)}`, `${lasts(w.left)} remaining`) : "",
      w.people > 1 ? tr(`забирают: ${w.people}`, `receiving: ${w.people}`) : "",
      w.straight === false ? tr("через посредника, поэтому медленнее", "via a relay, so it is slower") : "",
    ].filter(Boolean).join(" · "),
  }[w.stage];
  return w.trouble ? `${now} · ${w.trouble}` : now;
}

/** Код узнаётся и среди слов сообщения; точную проверку делает программа. */
export const looksLikeCode = (text: string) => /[0-9a-z](?:[\s–—-]*[0-9a-z]){15}/i.test(text);
