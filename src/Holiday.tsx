// Гирлянда по нижнему краю свёрнутого острова и снег из-под него.
const COLORS = ["#ff5a5a", "#ffd35a", "#5af28c", "#5ab8ff", "#d88cff"];

export function Holiday({ width, height }: { width: number; height: number }) {
  const lamps = Math.floor(width / 24);
  return (
    <div className="holiday" style={{ width, height: height + 46 }} aria-hidden>
      {Array.from({ length: lamps }, (_, i) => (
        <i
          key={`lamp${i}`}
          className="lamp"
          style={{
            left: `${((i + 0.5) / lamps) * 100}%`,
            top: height - 2 + (i % 2) * 3,
            color: COLORS[i % COLORS.length],
            animationDelay: `${(i % 5) * -0.4}s`,
          }}
        />
      ))}
      {Array.from({ length: 14 }, (_, i) => (
        <i
          key={`flake${i}`}
          className="flake"
          style={{ left: `${(i * 37) % 100}%`, top: height, animationDelay: `${(i * -0.7) % 4}s` }}
        />
      ))}
    </div>
  );
}
