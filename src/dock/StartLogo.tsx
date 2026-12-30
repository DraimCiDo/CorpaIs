import type { DockSettings } from "../settings";

/** Рисунок кнопки «Пуск». */
export function StartLogo({ look, image, tint, size }: { look: DockSettings["startLook"]; image?: string; tint?: string; size: number }) {
  if (look === "custom" && image) return <img src={image} alt="" width={size} height={size} draggable={false} />;
  if (look === "island") {
    return (
      <svg viewBox="0 0 24 24" width={size} height={size} aria-hidden>
        <rect x="2" y="7" width="20" height="10" rx="5" fill={tint || "currentColor"} />
        <circle cx="16.8" cy="12" r="2.4" fill="var(--accent)" />
      </svg>
    );
  }
  if (look === "dots") {
    return (
      <svg viewBox="0 0 24 24" width={size} height={size} fill={tint || "currentColor"} aria-hidden>
        {[5, 12, 19].flatMap((x) => [5, 12, 19].map((y) => <circle key={`${x}-${y}`} cx={x} cy={y} r="2.2" />))}
      </svg>
    );
  }
  return (
    <svg viewBox="0 0 24 24" width={size} height={size} fill={tint || (look === "accent" ? "var(--accent)" : "#2ea3f7")} aria-hidden>
      {[2.5, 12.7].flatMap((x) => [2.5, 12.7].map((y) => <rect key={`${x}-${y}`} x={x} y={y} width="8.8" height="8.8" rx="1.1" />))}
    </svg>
  );
}
