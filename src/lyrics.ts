// Слова песни из открытой базы LRCLIB, только для играющей и только если включено.
import { useEffect, useState } from "react";
import type { Track } from "./bridge";

export type Line = { at: number; text: string };

/** Разбирает LRC: «[01:02.50] строка», у строки может быть несколько меток. */
export function parseLrc(source: string): Line[] {
  const lines: Line[] = [];
  for (const row of source.split("\n")) {
    const stamps = [...row.matchAll(/\[(\d+):(\d+(?:\.\d+)?)\]/g)];
    const text = row.replace(/\[[^\]]*\]/g, "").trim();
    for (const [, minutes, seconds] of stamps) lines.push({ at: Number(minutes) * 60 + Number(seconds), text });
  }
  return lines.sort((a, b) => a.at - b.at);
}

export function lineAt(lines: Line[], position: number): string {
  let current = "";
  for (const line of lines) {
    if (line.at > position) break;
    current = line.text;
  }
  return current;
}

const cache = new Map<string, Promise<Line[]>>();

function load(track: Track): Promise<Line[]> {
  let found = cache.get(track.key);
  if (!found) {
    const query = new URLSearchParams({
      track_name: track.title,
      artist_name: track.artist,
      duration: String(Math.round(track.duration)),
    });
    found = fetch(`https://lrclib.net/api/get?${query}`)
      .then((r) => (r.ok ? r.json() : null))
      .then((data: { syncedLyrics?: string } | null) => parseLrc(data?.syncedLyrics ?? ""));
    // Сбой сети не запоминается: следующая попытка спросит снова.
    found.catch(() => cache.delete(track.key));
    cache.set(track.key, found);
  }
  return found;
}

/** Строка, которая звучит сейчас. Пусто, если слов нет или они выключены. */
export function useLyricLine(track: Track | null, enabled: boolean): string {
  const [lines, setLines] = useState<Line[]>([]);
  const [now, setNow] = useState({ at: 0, position: 0 });

  useEffect(() => {
    setLines([]);
    if (!enabled || !track?.title || !track.artist) return;
    let stale = false;
    load(track).then(
      (found) => !stale && setLines(found),
      () => {},
    );
    return () => {
      stale = true;
    };
  }, [enabled, track?.key]);

  useEffect(() => setNow({ at: performance.now(), position: track?.position ?? 0 }), [track?.position, track?.key]);

  const [, tick] = useState(0);
  useEffect(() => {
    if (!lines.length || !track?.playing) return;
    const timer = setInterval(() => tick((n) => n + 1), 250);
    return () => clearInterval(timer);
  }, [lines, track?.playing]);

  const position = now.position + (track?.playing ? (performance.now() - now.at) / 1000 : 0);
  return lineAt(lines, position);
}
