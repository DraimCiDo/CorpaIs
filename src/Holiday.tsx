// Гирлянда по краю свёрнутого острова, шапка снега и снег из-под него.
import { CSSProperties, Ref, memo } from "react";
import { garland } from "./garland";
import type { Settings } from "./settings";

export const COLORS = ["#ff4d4d", "#ffc83d", "#3ddc84", "#4aa8ff", "#e06bff"];

/** Разброс без случайности: снежинка с тем же номером всегда падает одинаково. */
export const spread = (i: number, salt: number) => {
  const v = Math.sin(i * 127.1 + salt * 311.7) * 43758.5453;
  return v - Math.floor(v);
};

/** Сугробы вдоль верхнего края капсулы. */
export function capPath(width: number): string {
  const from = 12;
  const to = width - 12;
  let d = `M ${from - 4} 7`;
  for (let x = from, i = 0; x < to; i++) {
    const step = Math.min(14 + spread(i, 5) * 16, to - x);
    d += ` Q ${(x + step / 2).toFixed(1)} ${(1.2 + spread(i, 6) * 2.6).toFixed(1)} ${(x + step).toFixed(1)} 5`;
    x += step;
  }
  return `${d} Q ${to + 4} 5 ${to + 4} 7 Q ${width / 2} 8.4 ${from - 4} 7 Z`;
}

type Props = {
  width: number;
  height: number;
  radius?: number;
  /** Отступ капсулы от края экрана; 0 — вырез. */
  gap: number;
  settings: Pick<Settings, "garland" | "snow" | "snowCap" | "snowDensity">;
  /** Остров сдвигает висящие лампочки вслед за волной. */
  lamps?: Ref<HTMLDivElement>;
};

export const Holiday = memo(function Holiday({ width, height, radius = 18, gap, settings, lamps }: Props) {
  const flakes = Math.round((width / 9) * (settings.snowDensity / 100));
  const points = settings.garland === "off" ? [] : garland(width, height, radius, gap);
  const bottom = height + gap;
  return (
    <div className={`holiday garland-${settings.garland}`} style={{ width }} aria-hidden>
      {settings.snow && Array.from({ length: flakes }, (_, i) => {
        const size = 1.6 + spread(i, 1) * 2;
        const time = 3.2 + spread(i, 2) * 3.4;
        return (
          <i
            key={i}
            className="flake"
            style={{
              left: `${spread(i, 3) * 100}%`,
              top: bottom - 2,
              width: size,
              height: size,
              animationDuration: `${time}s`,
              animationDelay: `${-spread(i, 4) * time}s`,
              "--drift": `${(spread(i, 7) - 0.5) * 34}px`,
              "--fall": `${62 + spread(i, 8) * 44}px`,
            } as CSSProperties}
          />
        );
      })}
      {settings.snowCap && gap > 0 && (
        <svg className="snow-cap" style={{ top: gap - 6 }} width={width} height="9">
          <path d={capPath(width)} />
        </svg>
      )}
      <div ref={lamps}>
        {points.map(({ x, y, angle, hanging }, i) => (
          <i
            key={i}
            className="lamp"
            data-x={hanging ? x : undefined}
            style={{
              left: x,
              top: y,
              rotate: `${angle}deg`,
              color: COLORS[i % COLORS.length],
              animationDelay: settings.garland === "wave" ? `${i * -0.12}s` : `${(i % 5) * -0.55}s`,
            }}
          />
        ))}
      </div>
    </div>
  );
});
