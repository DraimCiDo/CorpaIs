import { useEffect, useRef } from "react";

/** Вызывает `task` сразу и затем каждые `period` мс, пока `active`. */
export function usePoll(task: () => unknown, period: number, active = true): void {
  const latest = useRef(task);
  latest.current = task;
  useEffect(() => {
    if (!active) return;
    let timer = 0;
    let stopped = false;
    const run = async () => {
      try {
        await latest.current();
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
  }, [period, active]);
}
