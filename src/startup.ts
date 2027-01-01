import { subscribe } from "./bridge";

/** Ошибка отдельного запроса не должна отменять монтирование всего окна. */
export async function snapshot<T>(read: () => Promise<T>): Promise<T | undefined> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    return await Promise.race([
      read(),
      new Promise<undefined>((resolve) => { timer = setTimeout(() => resolve(undefined), 1500); }),
    ]);
  } catch (error) {
    console.warn("Первый снимок состояния:", error);
  } finally { clearTimeout(timer); }
}

/** Начальный запрос после установки подписки не теряет изменения во время запуска.
 * Если во время запроса пришло событие, его значение новее снимка. */
export function observe<T>(event: string, read: () => Promise<T>, apply: (value: T) => void, settled?: () => void): () => void {
  let active = true;
  let revision = 0;
  let delay = 250;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const refresh = async () => {
    const at = revision;
    const value = await snapshot(read);
    if (!active || at !== revision) return;
    if (value !== undefined) apply(value);
    else {
      // Долгий вход в Windows: продолжаем ждать, но не долбим IPC.
      timer = setTimeout(() => void refresh(), delay);
      delay = Math.min(delay * 2, 4000);
    }
    settled?.();
  };
  const stop = subscribe<T>(event, (value) => {
    revision++;
    clearTimeout(timer);
    if (active) apply(value);
  }, () => void refresh());
  return () => { active = false; clearTimeout(timer); stop(); };
}
