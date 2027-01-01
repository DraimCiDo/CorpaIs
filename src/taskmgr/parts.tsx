import { tr, language } from "../i18n";
// Общие части страниц диспетчера: поиск, таблица и кнопка с вопросом.
import { ReactNode, useEffect, useMemo, useState } from "react";
import { ArrowDown, ArrowUp, RefreshCw, Search } from "lucide-react";
import { call } from "../bridge";
import type { Act } from "./model";

export type PageProps = { onError: (message: string) => void };

/** Действие и всё, что нужно после него. Ошибку видно сверху окна. */
export const useAct = (onError: PageProps["onError"], after?: () => unknown) => {
  const [busy, setBusy] = useState(false);
  const act = async (what: Act) => {
    setBusy(true);
    try {
      await call("tm_act", { act: what });
    } catch (e) {
      onError(String(e));
    }
    await after?.();
    setBusy(false);
  };
  return { act, busy };
};

/** Список, который собирается при открытии страницы и по кнопке. */
export function useList<T>(ask: () => Promise<T[]>, onError: PageProps["onError"]) {
  const [list, setList] = useState<T[] | null>(null);
  const refresh = () => ask().then(setList, (e) => {
    setList((l) => l ?? []);
    onError(String(e));
  });
  useEffect(() => void refresh(), []);
  return { list, refresh };
}

export function Head({ title, note, query, setQuery, placeholder, refresh, children }: {
  title: string;
  note?: string;
  query?: string;
  setQuery?: (query: string) => void;
  placeholder?: string;
  refresh?: () => unknown;
  children?: ReactNode;
}) {
  return (
    <header className="tm-head">
      <h1>{title}{note && <small>{note}</small>}</h1>
      {children}
      {setQuery && (
        <label className="tm-find">
          <Search size={15} />
          <input type="search" value={query} placeholder={placeholder ?? tr("Поиск", "Search")} aria-label={placeholder ?? tr("Поиск", "Search")} onChange={(e) => setQuery(e.target.value)} onKeyDown={(e) => e.key === "Escape" && setQuery("")} />
        </label>
      )}
      {refresh && <button className="tm-button" title={tr("Обновить", "Refresh")} aria-label={tr("Обновить", "Refresh")} onClick={() => void refresh()}><RefreshCw size={15} /></button>}
    </header>
  );
}

/** Необратимое — со второго нажатия. */
export function Sure({ children, ask = tr("Точно?", "Are you sure?"), disabled, title, go }: { children: ReactNode; ask?: string; disabled?: boolean; title?: string; go: () => void }) {
  const [armed, setArmed] = useState(false);
  return (
    <button
      className={armed ? "tm-button is-armed" : "tm-button"}
      disabled={disabled}
      title={title}
      onPointerLeave={() => setArmed(false)}
      onBlur={() => setArmed(false)}
      onClick={() => {
        if (armed) go();
        setArmed(!armed);
      }}
    >
      {armed ? ask : children}
    </button>
  );
}

export type Column<T> = { id: string; title: string; width: string; value?: (row: T) => string | number; cell: (row: T) => ReactNode };

/** Таблица с порядком по любому столбцу. */
export function Table<T>({ rows, columns, id, first, down, empty }: { rows: T[] | null; columns: Column<T>[]; id: (row: T) => string; first: string; down?: boolean; empty: string }) {
  const [sort, setSort] = useState({ by: first, down: Boolean(down) });
  const sorted = useMemo(() => {
    const value = columns.find((c) => c.id === sort.by)?.value;
    if (!rows || !value) return rows;
    const order = (a: T, b: T) => {
      const [x, y] = [value(a), value(b)];
      return typeof x === "number" && typeof y === "number" ? x - y : String(x).localeCompare(String(y), language(), { numeric: true });
    };
    return [...rows].sort((a, b) => (sort.down ? order(b, a) : order(a, b)));
  }, [rows, sort]);
  const template = { gridTemplateColumns: columns.map((c) => c.width).join(" ") };
  return (
    <div className="tm-table" role="table">
      <div className="tm-row is-head" role="row" style={template}>
        {columns.map((c) => (
          <span key={c.id} role="columnheader" aria-sort={sort.by === c.id ? (sort.down ? "descending" : "ascending") : undefined}>
            {c.value ? (
              <button onClick={() => setSort((s) => ({ by: c.id, down: s.by === c.id && !s.down }))}>
                {c.title}{sort.by === c.id && (sort.down ? <ArrowDown size={12} /> : <ArrowUp size={12} />)}
              </button>
            ) : c.title}
          </span>
        ))}
      </div>
      {sorted?.map((row) => (
        <div key={id(row)} className="tm-row" role="row" style={template}>
          {columns.map((c) => <span key={c.id} role="cell">{c.cell(row)}</span>)}
        </div>
      ))}
      {!sorted ? <p className="tm-empty">{tr("Собираю список…", "Loading…")}</p> : !sorted.length && <p className="tm-empty">{empty}</p>}
    </div>
  );
}

export const has = (query: string, ...texts: (string | null | undefined)[]) =>
  texts.some((t) => t?.toLowerCase().includes(query.trim().toLowerCase()));
