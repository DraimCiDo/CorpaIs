import { Kind, describe } from "./weather";

const CLOUD = "M7.2 18.6a4.6 4.6 0 0 1-.7-9.15 6 6 0 0 1 11.5-.75 5 5 0 0 1-.8 9.9Z";
const DROPS = [8, 12, 16];

const Sun = ({ x, y, r }: { x: number; y: number; r: number }) => (
  <g className="wi-sun">
    <g className="wi-rays" style={{ transformOrigin: `${x}px ${y}px` }}>
      {Array.from({ length: 8 }, (_, i) => (
        <line key={i} x1={x} x2={x} y1={y - r - 1.9} y2={y - r - 3.6} transform={`rotate(${i * 45} ${x} ${y})`} />
      ))}
    </g>
    <circle cx={x} cy={y} r={r} />
  </g>
);

const Moon = ({ x, y, r }: { x: number; y: number; r: number }) => (
  <path
    className="wi-moon"
    d={`M${x + r * 0.2} ${y - r}a${r} ${r} 0 1 0 ${r * 0.85} ${r * 1.35}a${r * 0.86} ${r * 0.86} 0 0 1 ${-r * 0.85} ${-r * 1.35}Z`}
  />
);

function picture(kind: Kind, day: boolean) {
  const Light = day ? Sun : Moon;
  if (kind === "clear") return <Light x={12} y={12} r={day ? 5 : 8} />;
  if (kind === "partly") {
    return (
      <>
        <Light x={16.2} y={8} r={day ? 3.6 : 4.8} />
        <path className="wi-cloud" d={CLOUD} transform="translate(-.6 2.6) scale(.9)" />
      </>
    );
  }
  if (kind === "cloudy") {
    return (
      <>
        <path className="wi-cloud is-back" d={CLOUD} transform="translate(8.4 .6) scale(.62)" />
        <path className="wi-cloud" d={CLOUD} transform="translate(-.4 2) scale(.92)" />
      </>
    );
  }
  // Облако с тем, что из него идёт.
  return (
    <>
      {kind === "fog"
        ? [18.4, 21.6].map((y, i) => <line key={y} className="wi-fog" x1={5 + i * 2} x2={17 + i * 2} y1={y} y2={y} />)
        : kind === "snow"
          ? DROPS.map((x, i) => <circle key={x} className="wi-snow" cx={x} cy={19} r={1.15} style={{ animationDelay: `${i * -0.7}s` }} />)
          : DROPS.filter((_, i) => kind !== "storm" || i !== 1).map((x, i) => (
              <line
                key={x}
                className={kind === "drizzle" ? "wi-rain is-light" : "wi-rain"}
                x1={x + 0.6}
                x2={x - 0.5}
                y1={17.6}
                y2={kind === "drizzle" ? 19.2 : 20.8}
                style={{ animationDelay: `${i * -0.35}s` }}
              />
            ))}
      <path className="wi-cloud" d={CLOUD} transform="translate(0 -3.2) scale(1)" />
      {kind === "storm" && <path className="wi-bolt" d="M12.8 13.2 9.4 18.6h2.7l-1 4.4 4.3-6h-2.8l1.5-3.8Z" />}
    </>
  );
}

/** Цветной значок погоды: осадки идут, лучи вращаются. */
export function WeatherIcon({ code, day = true, size = 18 }: { code: number; day?: boolean; size?: number }) {
  const { kind, title } = describe(code);
  return (
    <svg className="wi" width={size} height={size} viewBox="0 0 24 24" role="img" aria-label={title}>
      {picture(kind, day)}
    </svg>
  );
}
