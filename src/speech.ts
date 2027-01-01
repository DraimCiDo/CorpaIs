import { tr } from "./islandI18n";
// Готовность диктовки. Модель речи скачивается один раз, при первом нажатии на микрофон.
import { useSyncExternalStore } from "react";
import { call, subscribe } from "./bridge";

let percent: number | null = null;
const listeners = new Set<() => void>();
const set = (value: number | null) => {
  percent = value;
  listeners.forEach((listener) => listener());
};
// Загрузку могло начать другое окно.
subscribe<number>("speech-progress", (next) => set(next >= 100 ? null : next));

/** Сколько процентов модели скачано; `null`, если загрузка не идёт. */
export const useSpeechDownload = () =>
  useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    () => percent,
  );

export async function downloadSpeech(): Promise<void> {
  set(0);
  try {
    await call("speech_download");
  } finally {
    set(null);
  }
}

export const cancelSpeechDownload = () => void call("speech_cancel");

/**
 * `true` — можно говорить сразу. `false` — модель пришлось скачивать: микрофон
 * после этого сам не включается, человек мог уже отойти.
 */
export async function prepareSpeech(): Promise<boolean> {
  if (percent !== null) throw tr("Модель для голоса ещё скачивается", "The voice model is still downloading");
  if ((await call("speech_status")).ready) return true;
  await downloadSpeech();
  return false;
}
