import { Music } from "lucide-react";
import { Track } from "./bridge";
import { usePosition } from "./lyrics";
import type { Settings } from "./settings";

export const Art = ({ track, className }: { track: Track; className?: string }) =>
  track.art
    ? <img className={className} src={track.art} alt="" draggable={false} />
    : <span className={`${className ?? ""} no-art`}><Music size="55%" /></span>;

/** Музыка в пилюле: обложка и название. Вместо остальных видов стоит `MiniPlayer`, а здесь они видны на паузе. */
export function MusicPill({ track, style, active }: { track: Track; style: Settings["pillMusic"]; active: boolean }) {
  const titled = style !== "normal";
  const position = usePosition(track, active && titled);
  const progress = track.duration ? (position / track.duration) * 100 : 0;

  return (
    <div className="music-pill">
      <Art track={track} className="music-art" />
      {titled && (
        <span className="music-text">
          <span className="line" title={track.title}>{track.title}</span>
          <span className="progress"><span style={{ width: `${progress}%` }} /></span>
        </span>
      )}
    </div>
  );
}
