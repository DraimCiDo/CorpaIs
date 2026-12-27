import { useRef, useState } from "react";
import { Track, call } from "./bridge";
import { usePoll } from "./usePoll";

/** Текущий трек. Обложка запрашивается только при смене трека. */
export function useTrack(period: number, active = true) {
  const [track, setTrack] = useState<Track | null>(null);
  const known = useRef({ key: "", art: null as string | null });
  const missed = useRef(0);

  const refresh = async () => {
    const next = await call("media", { known: known.current.key });
    if (!next) {
      // Между песнями плеер на миг остаётся без названия: пилюля от этого не мигает.
      if (++missed.current > 1) setTrack(null);
      return;
    }
    missed.current = 0;
    if (next.key !== known.current.key) {
      known.current = { key: next.key, art: next.art };
    }
    // Некоторые плееры присылают обложку позже названия.
    if (!known.current.art) known.current.key = "";
    setTrack({ ...next, art: next.art ?? known.current.art });
  };
  usePoll(refresh, period, active);

  return { track, refresh };
}
