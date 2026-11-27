import { Pause, Play, SkipBack, SkipForward } from "lucide-react";
import { Track, call } from "./bridge";
import { useLyricLine } from "./lyrics";
import type { Settings } from "./settings";

export type MusicStyle = Settings["pillMusic"];

/** Насколько шире становится пилюля при таком виде. */
export const MUSIC_WIDTH: Record<MusicStyle, number> = { normal: 0, titled: 170, mini: 190, lyrics: 190 };

const control = (action: "toggle" | "next" | "previous") => void call("media_control", { action });

/** Вид пилюли, пока играет музыка: с названием, мини-плеер или строка песни. */
export function MusicPill({ track, style, lyrics }: { track: Track; style: MusicStyle; lyrics: boolean }) {
  const line = useLyricLine(track, lyrics && style !== "titled");
  const progress = track.duration ? (track.position / track.duration) * 100 : 0;

  return (
    <div className={`music-pill is-${style}`}>
      {track.art ? <img src={track.art} alt="" /> : <span className="music-art" />}
      <span className="music-text">
        <span className="line">{style === "lyrics" && line ? line : track.title}</span>
        {style === "mini" && <span className="line dim">{line || track.artist}</span>}
        {style !== "lyrics" && (
          <span className="progress"><span style={{ width: `${progress}%` }} /></span>
        )}
      </span>
      {style === "mini" && (
        <span className="music-buttons" onClick={(e) => e.stopPropagation()}>
          <button aria-label="Предыдущий" onClick={() => control("previous")}><SkipBack size={14} /></button>
          <button aria-label={track.playing ? "Пауза" : "Играть"} onClick={() => control("toggle")}>
            {track.playing ? <Pause size={15} /> : <Play size={15} />}
          </button>
          <button aria-label="Следующий" onClick={() => control("next")}><SkipForward size={14} /></button>
        </span>
      )}
    </div>
  );
}
