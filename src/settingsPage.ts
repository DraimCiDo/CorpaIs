// Открыть настройки сразу на нужном разделе. Их окна может ещё не быть, поэтому
// раздел передаётся через общее для окон хранилище, а не событием.
import { call } from "./bridge";

const KEY = "settings-page";

export function openSettings(page: string): Promise<void> {
  localStorage.setItem(KEY, page);
  return call("settings_open");
}

export function onSettingsPage(open: (page: string) => void): () => void {
  const take = () => {
    const page = localStorage.getItem(KEY);
    if (!page) return;
    localStorage.removeItem(KEY);
    open(page);
  };
  take();
  window.addEventListener("storage", take);
  return () => window.removeEventListener("storage", take);
}
