import { tr } from "../i18n";
// График за последнюю минуту: линии, сетка и подсказка под указателем.
import { useState } from "react";

export const POINTS = 60;
export type Series = { name: string; values: (number | null)[]; dashed?: boolean };

/** Точка, где линии ещё нет, рвёт её: выдумывать ноль нельзя. */
export function linePath(values: (number | null)[], top: number): string {
  const from = POINTS - values.length;
  let drawn = false;
  return values
    .map((v, i) => {
      if (v === null) {
        drawn = false;
        return "";
      }
      const at = `${(((from + i) / (POINTS - 1)) * 100).toFixed(2)} ${(100 - Math.min(1, v / (top || 1)) * 100).toFixed(2)}`;
      const step = `${drawn ? "L" : "M"}${at}`;
      drawn = true;
      return step;
    })
    .join("");
}

const area = (values: (number | null)[], top: number) => {
  const line = linePath(values.map((v) => v ?? 0), top);
  return values.length > 1 && `${line}L100 100L${(((POINTS - values.length) / (POINTS - 1)) * 100).toFixed(2)} 100Z`;
};

export function Spark({ values, top }: { values: (number | null)[]; top: number }) {
  return (
    <svg className="tm-spark" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden>
      <path className="tm-area" d={area(values, top) || undefined} />
      <path className="tm-line" d={linePath(values, top)} />
    </svg>
  );
}

export function Graph({ title, series, top, format, small }: { title: string; series: Series[]; top: number; format: (value: number) => string; small?: boolean }) {
  const [at, setAt] = useState<number | null>(null);
  const from = POINTS - series[0].values.length;
  const shown = at !== null && at >= from ? at : null;
  const last = (s: Series) => s.values.at(-1) ?? null;
  return (
    <figure className={small ? "tm-graph is-small" : "tm-graph"}>
      <figcaption>
        <b>{title}</b>
        {series.map((s) => (
          <span key={s.name}>
            {series.length > 1 && <i className={s.dashed ? "is-dashed" : undefined} />}
            {series.length > 1 && `${s.name} `}<strong>{last(s) === null ? "—" : format(last(s)!)}</strong>
          </span>
        ))}
        {!small && <small>{format(top)}</small>}
      </figcaption>
      <div
        className="tm-plot"
        onPointerMove={(e) => {
          const box = e.currentTarget.getBoundingClientRect();
          setAt(Math.max(0, Math.min(POINTS - 1, Math.round(((e.clientX - box.left) / box.width) * (POINTS - 1)))));
        }}
        onPointerLeave={() => setAt(null)}
      >
        <svg viewBox="0 0 100 100" preserveAspectRatio="none" role="img" aria-label={`${title}: ${series.map((s) => `${s.name} ${last(s) === null ? tr("неизвестно", "unknown") : format(last(s)!)}`).join(", ")}`}>
          {!small && [25, 50, 75].map((y) => <path key={y} className="tm-grid" d={`M0 ${y}H100`} />)}
          {series.length === 1 && <path className="tm-area" d={area(series[0].values, top) || undefined} />}
          {series.map((s) => <path key={s.name} className={s.dashed ? "tm-line is-dashed" : "tm-line"} d={linePath(s.values, top)} />)}
        </svg>
        {shown !== null && (
          <div className={shown > POINTS / 2 ? "tm-tip is-left" : "tm-tip"} style={{ left: `${(shown / (POINTS - 1)) * 100}%` }}>
            <span>
              {series.map((s) => {
                const value = s.values[shown - from];
                return <span key={s.name}><strong>{value === null || value === undefined ? "—" : format(value)}</strong> {series.length > 1 && s.name}</span>;
              })}
              <small>{shown === POINTS - 1 ? tr("сейчас", "now") : tr(`${POINTS - 1 - shown} с назад`, `${POINTS - 1 - shown} s ago`)}</small>
            </span>
          </div>
        )}
      </div>
      {!small && <footer><span>{tr("минуту назад", "a minute ago")}</span><span>{tr("сейчас", "now")}</span></footer>}
    </figure>
  );
}
