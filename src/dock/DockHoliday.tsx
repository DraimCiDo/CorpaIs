// Праздник на своей панели задач: гирлянда по краю, шапка снега и снег внутри.
// Наружу снег не идёт: там окно панели закрывало бы щелчкам дорогу к чужим окнам.
import { CSSProperties, memo, useLayoutEffect, useRef, useState } from "react";
import { COLORS, capPath, spread } from "../Holiday";
import { dockLamps } from "../garland";
import type { DockSettings, Settings } from "../settings";

export const DockHoliday = memo(function DockHoliday({ dock, settings }: {
  dock: Pick<DockSettings, "shape" | "edge" | "width">;
  settings: Pick<Settings, "garland" | "snow" | "snowCap" | "snowDensity">;
}) {
  const place = useRef<HTMLDivElement>(null);
  const [{ width, height }, setSize] = useState({ width: 0, height: 0 });
  useLayoutEffect(() => {
    const element = place.current!;
    const watcher = new ResizeObserver(() => setSize({ width: element.offsetWidth, height: element.offsetHeight }));
    watcher.observe(element);
    return () => watcher.disconnect();
  }, []);
  const lamps = width && settings.garland !== "off" ? dockLamps(width, height, height * 0.36, dock) : [];
  const flakes = settings.snow ? Math.min(90, Math.round((width / 20) * (settings.snowDensity / 100))) : 0;
  return (
    <div ref={place} className={`dock-holiday garland-${settings.garland}`} aria-hidden>
      <div className="dock-snow">
        {Array.from({ length: flakes }, (_, i) => {
          const size = 1.6 + spread(i, 1) * 1.8;
          const time = 3.4 + spread(i, 2) * 3.4;
          return (
            <i key={i} className="flake" style={{
              left: `${spread(i, 3) * 100}%`, top: -3, width: size, height: size,
              animationDuration: `${time}s`, animationDelay: `${-spread(i, 4) * time}s`,
              "--drift": `${(spread(i, 7) - 0.5) * 26}px`, "--fall": `${height}px`,
            } as CSSProperties} />
          );
        })}
      </div>
      {settings.snowCap && width > 40 && (dock.shape === "island" || dock.edge === "bottom") && (
        <svg className="snow-cap" style={{ top: -6 }} width={width} height="9"><path d={capPath(width)} /></svg>
      )}
      {lamps.map(({ x, y, angle }, i) => (
        <i key={i} className="lamp" style={{ left: x, top: y, rotate: `${angle}deg`, color: COLORS[i % COLORS.length], animationDelay: settings.garland === "wave" ? `${i * -0.12}s` : `${(i % 5) * -0.55}s` }} />
      ))}
    </div>
  );
});
