import { useRef, useState } from "react";
import { Track, call } from "./bridge";
import { usePoll } from "./usePoll";

/** Текущий трек. Обложка запрашивается только при смене трека. */
export function useTrack(period: number, active = true) {
  const [track, setTrack] = useState<Track | null>(null);
  const known = useRef({ key: "", art: null as string | null });

  const refresh = async () => {
    const next = await call("media", { known: known.current.key });
    if (next && next.key !== known.current.key) known.current = { key: next.key, art: next.art };
    // Некоторые плееры присылают обложку позже названия.
    if (next && !known.current.art) known.current.key = "";
    setTrack(next && { ...next, art: next.art ?? known.current.art });
  };
  usePoll(refresh, period, active);

  return { track, refresh };
}
