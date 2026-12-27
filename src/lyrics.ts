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

/** Номер звучащей строки; −1 до первой. */
export function indexAt(lines: Line[], position: number): number {
  let index = -1;
  while (index + 1 < lines.length && lines[index + 1].at <= position) index++;
  return index;
}

/** Название без пометок, которых в базе нет: «(feat. …)», «- Remastered 2011», «[Official Video]». */
export function cleanTitle(title: string): string {
  const extra = "feat|ft\\.|with |remaster|official|video|audio|lyric|live|version|edit|mono|stereo|explicit|deluxe|bonus|prod";
  const clean = title
    .replace(new RegExp(`\\s*[([][^)\\]]*(?:${extra})[^)\\]]*[)\\]]`, "gi"), "")
    .replace(new RegExp(`\\s+[-–—]\\s+[^-–—]*(?:${extra})[^-–—]*$`, "i"), "")
    .trim();
  return clean || title;
}

type Entry = { syncedLyrics?: string | null; duration?: number };

/** Из найденного подходит только запись со временем строк и почти той же длины. */
export function bestEntry(entries: Entry[], duration: number): Entry | null {
  const distance = (e: Entry) => (duration && e.duration ? Math.abs(e.duration - duration) : 0);
  return (
    entries
      .filter((e) => e.syncedLyrics && distance(e) <= 6)
      .sort((a, b) => distance(a) - distance(b))[0] ?? null
  );
}

const API = "https://lrclib.net/api";

async function request<T>(path: string, query: Record<string, string>): Promise<T | null> {
  const response = await fetch(`${API}/${path}?${new URLSearchParams(query)}`);
  if (response.status === 404) return null;
  if (!response.ok) throw new Error(`LRCLIB: ${response.status}`);
  return (await response.json()) as T;
}

async function find({ title, artist, duration }: Track): Promise<Line[]> {
  const exact = await request<Entry>("get", {
    track_name: title,
    artist_name: artist,
    duration: String(Math.round(duration)),
  });
  if (exact?.syncedLyrics) return parseLrc(exact.syncedLyrics);
  // Точного совпадения нет: плееры дописывают к названию и исполнителю лишнее.
  const first = artist.split(/,|;| & | feat/i)[0].trim();
  const found = await request<Entry[]>("search", { track_name: cleanTitle(title), artist_name: first });
  return parseLrc(bestEntry(found ?? [], duration)?.syncedLyrics ?? "");
}

const cache = new Map<string, Promise<Line[]>>();

function load(track: Track): Promise<Line[]> {
  // Длина бывает неизвестна в первые секунды, и с ней поиск даст другой ответ.
  const key = `${track.artist}\n${track.title}\n${Math.round(track.duration)}`;
  let found = cache.get(key);
  if (!found) {
    found = find(track);
    // Сбой сети не запоминается: следующая попытка спросит снова.
    found.catch(() => cache.delete(key));
    cache.set(key, found);
  }
  return found;
}

/** Слова со временем. Пусто, если их нет или они выключены. */
export function useLyrics(track: Track | null, enabled: boolean): Line[] {
  const [lines, setLines] = useState<Line[]>([]);
  const [attempt, setAttempt] = useState(0);
  const length = Math.round(track?.duration ?? 0);

  useEffect(() => {
    setLines([]);
    if (!enabled || !track?.title || !track.artist) return;
    let stale = false;
    let retry = 0;
    load(track).then(
      (found) => !stale && setLines(found),
      () => {
        if (!stale) retry = window.setTimeout(() => setAttempt((n) => n + 1), 15_000);
      },
    );
    return () => {
      stale = true;
      clearTimeout(retry);
    };
  }, [enabled, track?.key, length, attempt]);
  return lines;
}

/** Место в песне, которое идёт и между ответами плеера. `period` — как часто обновлять, мс. */
export function usePosition(track: Track | null, active: boolean, period = 250): number {
  const [seen, setSeen] = useState({ at: performance.now(), position: track?.position ?? 0 });
  useEffect(
    () => setSeen({ at: performance.now(), position: track?.position ?? 0 }),
    // Объект новый при каждом ответе плеера, даже если место не сдвинулось.
    [track],
  );
  const [, tick] = useState(0);
  const running = active && Boolean(track?.playing);
  useEffect(() => {
    if (!running) return;
    const timer = setInterval(() => tick((n) => n + 1), period);
    return () => clearInterval(timer);
  }, [running, period]);
  const position = seen.position + (track?.playing ? (performance.now() - seen.at) / 1000 : 0);
  return track?.duration ? Math.min(position, track.duration) : position;
}
