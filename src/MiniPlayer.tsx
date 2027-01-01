import { tr } from "./islandI18n";
// Мини-плеер: стоит вместо пилюли, пока играет музыка.
import { ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Maximize2, MessageSquareQuote, Pause, Play, SkipBack, SkipForward } from "lucide-react";
import { Track, call } from "./bridge";
import { formatClock } from "./behavior";
import { Line, indexAt, usePosition } from "./lyrics";
import { Art } from "./MusicPill";
import type { Settings } from "./settings";
import { Forecast, temperature } from "./weather";
import { WeatherIcon } from "./WeatherIcon";

export const PLAYER = { width: 400, height: 154, radius: 30 };
/** Ширина вместе со словами песни. */
export const PLAYER_WIDE = 632;

const ROW = 25;

const time = (seconds: number) => {
  const s = Math.max(0, Math.floor(seconds));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
};

function Lyrics({ lines, position }: { lines: Line[]; position: number }) {
  const index = indexAt(lines, position);
  const list = useRef<HTMLOListElement>(null);
  const [offset, setOffset] = useState(0);
  // Длинные строки переносятся, поэтому место текущей измеряется.
  useLayoutEffect(() => {
    const row = list.current?.children[Math.max(0, index)] as HTMLElement | undefined;
    if (row) setOffset(row.offsetTop + row.offsetHeight / 2);
  }, [index, lines]);
  return (
    <aside className="mini-lyrics" aria-label={tr("Слова песни", "Lyrics")}>
      <ol ref={list} style={{ transform: `translateY(${52 - offset}px)` }}>
        {lines.map((line, i) => (
          <li key={i} className={i === index ? "is-now" : i < index ? "is-past" : undefined} style={{ minHeight: ROW }}>
            {line.text || "♪"}
          </li>
        ))}
      </ol>
    </aside>
  );
}

type Props = {
  track: Track;
  refresh: () => Promise<void>;
  lines: Line[];
  lyricsOn: boolean;
  onLyrics: () => void;
  onExpand: () => void;
  settings: Settings;
  weather: Forecast | null;
  /** Точки камеры и микрофона. */
  dots?: ReactNode;
};

export function MiniPlayer({ track, refresh, lines, lyricsOn, onLyrics, onExpand, settings, weather, dots }: Props) {
  const position = usePosition(track, true);
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const timer = setInterval(() => setNow(new Date()), 1000);
    return () => clearInterval(timer);
  }, []);
  // Нажатие видно сразу, не дожидаясь ответа плеера.
  const [wanted, setWanted] = useState<boolean | null>(null);
  useEffect(() => setWanted(null), [track]);
  const playing = wanted ?? track.playing;

  const control = (action: "toggle" | "next" | "previous") => {
    if (action === "toggle") setWanted(!playing);
    void call("media_control", { action }).then(() => setTimeout(() => void refresh(), 350));
  };
  const share = track.duration ? Math.min(100, (position / track.duration) * 100) : 0;

  return (
    <section className={lines.length ? "mini-player has-lyrics" : "mini-player"} aria-label={tr("Мини-плеер", "Mini player")}>
      <div className="mini-main">
        <header>
          <Art track={track} className="mini-art" />
          <span className="mini-names">
            <strong className="line" title={track.title}>{track.title}</strong>
            <span className="line dim">{track.artist}</span>
          </span>
          <span className="mini-side">
            <span className="mini-state">
              {dots}
              <span className={playing ? "bars" : "bars is-still"} aria-hidden><i /><i /><i /><i /></span>
            </span>
            {settings.showClock && <span>{formatClock(now, settings.timeFormat, false)}</span>}
            {weather && (
              <span className="pill-weather">
                <WeatherIcon code={weather.now.code} day={weather.now.day} size={17} />
                {temperature(weather.now.temperature)}
              </span>
            )}
          </span>
        </header>
        <div className="mini-progress">
          <time>{time(position)}</time>
          <span className="mini-bar"><span style={{ width: `${share}%` }} /></span>
          <time>{track.duration ? `−${time(track.duration - position)}` : ""}</time>
        </div>
        <footer>
          <button
            className={lyricsOn ? "is-on" : undefined}
            title={lyricsOn ? (lines.length ? tr("Убрать слова песни", "Hide lyrics") : tr("Слов этой песни в LRCLIB нет", "Lyrics unavailable in LRCLIB")) : tr("Слова песни (LRCLIB)", "Lyrics (LRCLIB)")}
            aria-label={tr("Слова песни", "Lyrics")}
            aria-pressed={lyricsOn}
            onClick={onLyrics}
          >
            <MessageSquareQuote size={17} />
          </button>
          <span className="mini-keys">
            <button aria-label={tr("Предыдущий", "Previous")} onClick={() => control("previous")}><SkipBack size={18} fill="currentColor" /></button>
            <button className="mini-play" aria-label={playing ? tr("Пауза", "Pause") : tr("Играть", "Play")} onClick={() => control("toggle")}>
              {playing ? <Pause size={17} fill="currentColor" strokeWidth={1} /> : <Play size={17} fill="currentColor" />}
            </button>
            <button aria-label={tr("Следующий", "Next")} onClick={() => control("next")}><SkipForward size={18} fill="currentColor" /></button>
          </span>
          <button title={tr("Развернуть остров", "Expand island")} aria-label={tr("Развернуть остров", "Expand island")} onClick={onExpand}><Maximize2 size={16} /></button>
        </footer>
      </div>
      {lines.length > 0 && <Lyrics lines={lines} position={position} />}
      {lines.length > 0 && <small>LRCLIB</small>}
    </section>
  );
}
