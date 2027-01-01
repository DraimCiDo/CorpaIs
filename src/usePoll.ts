import { tr } from "./i18n";
import { useEffect, useRef } from "react";

/** Дольше ответа не ждём: одна зависшая команда остановила бы опрос навсегда. */
const PATIENCE = 10_000;

export const within = async (task: unknown, limit = PATIENCE): Promise<void> => {
  let timer = 0;
  const late = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new Error(tr("Нет ответа", "No response"))), limit) as unknown as number;
  });
  try {
    await Promise.race([task, late]);
  } finally {
    clearTimeout(timer);
  }
};

/** Вызывает `task` сразу и затем каждые `period` мс, пока `active`. */
export function usePoll(task: () => unknown, period: number, active = true, refreshKey?: unknown): void {
  const latest = useRef(task);
  latest.current = task;
  useEffect(() => {
    if (!active) return;
    let timer = 0;
    let stopped = false;
    const run = async () => {
      try {
        await within(latest.current());
      } catch (error) {
        console.error(error);
      }
      if (!stopped) timer = window.setTimeout(run, period);
    };
    void run();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [period, active, refreshKey]);
}
