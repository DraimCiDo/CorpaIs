// Гирлянда по краю свёрнутого острова, шапка снега и снег из-под него.
import type { Settings } from "./settings";

const COLORS = ["#ff5a5a", "#ffd35a", "#5af28c", "#5ab8ff", "#d88cff"];

/** `capTop` — где лежит шапка снега (только у капсулы). */
export function Holiday({ width, height, settings, capTop }: {
  width: number;
  height: number;
  settings: Settings;
  capTop?: number;
}) {
  const lamps = Math.floor(width / 24);
  const flakes = Math.round(14 * (settings.snowDensity / 100));
  return (
    <div className={`holiday garland-${settings.garland}`} style={{ width, height: height + 46 }} aria-hidden>
      {settings.garland !== "off" &&
        Array.from({ length: lamps }, (_, i) => (
          <i
            key={`lamp${i}`}
            className="lamp"
            style={{
              left: `${((i + 0.5) / lamps) * 100}%`,
              top: height - 2 + (i % 2) * 3,
              color: COLORS[i % COLORS.length],
              animationDelay: settings.garland === "wave" ? `${i * -0.12}s` : `${(i % 5) * -0.4}s`,
            }}
          />
        ))}
      {settings.snow &&
        Array.from({ length: flakes }, (_, i) => (
          <i
            key={`flake${i}`}
            className="flake"
            style={{ left: `${(i * 37) % 100}%`, top: height, animationDelay: `${(i * -0.7) % 4}s` }}
          />
        ))}
      {settings.snowCap && capTop !== undefined && (
        <svg className="snow-cap" style={{ top: capTop - 5 }} width={width} height="12" viewBox="0 0 100 12" preserveAspectRatio="none">
          <path d="M8 8 Q10 2 18 5 Q24 0 34 4 Q42 0 52 4 Q60 1 68 5 Q78 1 84 5 Q92 3 93 8 Q80 11 70 8 Q60 10 50 8 Q38 11 28 8 Q18 11 8 8 Z" fill="#fff" />
        </svg>
      )}
    </div>
  );
}
