import { useCallback, useEffect, useRef, useState } from "react";
import { usePoll } from "../usePoll";

/** Later reads win, including the read-back after a write. Never resurrect stale state after unmount. */
export function useControlReading<T>(read: () => Promise<T>, period: number, active = true) {
  const [value, setValue] = useState<T>();
  const sequence = useRef(0);
  const fn = useRef(read);
  fn.current = read;
  const refresh = useCallback(async () => {
    const id = ++sequence.current;
    try {
      const result = await fn.current();
      if (sequence.current === id) setValue(result);
    } catch (e) {
      if (sequence.current === id) setValue(undefined);
      throw e;
    }
  }, []);
  useEffect(() => () => { sequence.current++; }, [active]);
  usePoll(refresh, period, active);
  return [value, refresh] as const;
}
