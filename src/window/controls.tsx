import { tr } from "../i18n";
// Кирпичики окна настроек: карточки, строки, плитки и выбор картинкой.
import { ReactNode, createContext, useContext, useEffect, useState } from "react";
import { ChevronRight } from "lucide-react";
import { ISLAND_COLORS } from "../behavior";
import { call } from "../bridge";
import { linux } from "../platform";

/** Что ищут; пусто — показывается всё. */
export const Query = createContext("");

export const matches = (query: string, ...texts: (string | undefined)[]) => {
  const plain = (text: string) => text.toLowerCase().replaceAll("ё", "е");
  const all = plain(texts.filter(Boolean).join(" "));
  return plain(query).split(/\s+/).every((word) => all.includes(word));
};

/** Нашлось имя раздела — он показывается целиком. */
function Scope({ title, children }: { title?: string; children: ReactNode }) {
  const query = useContext(Query);
  return <Query.Provider value={title && matches(query, title) ? "" : query}>{children}</Query.Provider>;
}

export const Card = ({ title, children }: { title?: string; children: ReactNode }) => (
  <div className="block">
    {title && <h2>{title}</h2>}
    <Scope title={title}><section className="group">{children}</section></Scope>
  </div>
);

export function Row({ title, note, children, wide, below }: {
  title: string;
  note?: string;
  children?: ReactNode;
  wide?: boolean;
  /** Поле под строкой: оно находится вместе с ней. */
  below?: ReactNode;
}) {
  if (!matches(useContext(Query), title, note)) return null;
  const row = (
    <div className={wide ? "row is-wide" : "row"}>
      <span className="row-text">
        {title}
        {note && <small>{note}</small>}
      </span>
      {children}
    </div>
  );
  return below ? <div>{row}{below}</div> : row;
}

export const Tiles = ({ title, children }: { title?: string; children: ReactNode }) => (
  <div className="block">
    {title && <h2>{title}</h2>}
    <Scope title={title}><section className="live-tiles">{children}</section></Scope>
  </div>
);

/** Плитка: сверху то, что появится на острове, снизу название и переключатель или переход. */
export function Tile({ title, note, wide, on, change, go, disabled, picture, children }: {
  title: string;
  note?: string;
  wide?: boolean;
  on?: boolean;
  change?: (on: boolean) => void;
  go?: () => void;
  disabled?: boolean;
  picture: ReactNode;
  /** Уточнение: выбор вида прямо в плитке. */
  children?: ReactNode;
}) {
  if (!matches(useContext(Query), title, note)) return null;
  return (
    <div className={`live-tile${wide ? " is-wide" : ""}${on === false ? " is-off" : ""}`}>
      <div className="tile-picture" inert aria-hidden>{picture}</div>
      {children}
      <footer>
        <span className="row-text">{title}{note && <small>{note}</small>}</span>
        {change && <Toggle label={title} on={Boolean(on)} disabled={disabled} change={change} />}
        {go && <button className="tile-go" aria-label={tr(`Открыть: ${title}`, `Open: ${title}`)} onClick={go}><ChevronRight size={18} /></button>}
      </footer>
    </div>
  );
}

/** Выбор вида по картинке. */
export function Picks<T extends string>({ title, note, value, options, change }: {
  title: string;
  note?: string;
  value: T;
  options: [T, string, ReactNode][];
  change: (value: T) => void;
}) {
  if (!matches(useContext(Query), title, note, ...options.map(([, name]) => name))) return null;
  return (
    <div className="block">
      <h2>{title}</h2>
      <div className="picks">
        {options.map(([id, name, picture]) => (
          <div key={id} className="pick">
            <div className="pick-picture" inert aria-hidden>{picture}</div>
            {name}
            <button type="button" aria-label={name} aria-pressed={id === value} onClick={() => change(id)} />
          </div>
        ))}
      </div>
      {note && <p className="credit">{note}</p>}
    </div>
  );
}

export const Toggle = ({ on, change, label, disabled }: { on: boolean; change: (on: boolean) => void; label: string; disabled?: boolean }) => (
  <input type="checkbox" role="switch" aria-label={label} checked={on} disabled={disabled} onChange={(e) => change(e.target.checked)} />
);

/** Строка с переключателем: подпись строки служит и названием переключателя. */
export const Switch = ({ title, note, on, change, disabled }: { title: string; note?: string; on: boolean; change: (on: boolean) => void; disabled?: boolean }) => (
  <Row title={title} note={note}>
    <Toggle label={title} on={on} change={change} disabled={disabled} />
  </Row>
);

export function Choice<T extends string>({ value, options, change }: { value: T; options: [T, string][]; change: (value: T) => void }) {
  return (
    <span className="switch">
      {options.map(([id, label]) => (
        <button type="button" key={id} aria-pressed={id === value} onClick={() => change(id)}>{label}</button>
      ))}
    </span>
  );
}

/** Предпросмотр меняется на ходу, а настройка сохраняется, когда ползунок отпущен. */
export function Slider({ label, value, min, max, unit, change, peek }: {
  label: string;
  value: number;
  min: number;
  max: number;
  unit: string;
  change: (v: number) => void;
  peek?: (v: number) => void;
}) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const commit = () => draft !== value && change(draft);
  return (
    <span className="slider">
      <input
        type="range"
        aria-label={label}
        min={min}
        max={max}
        value={draft}
        onChange={(e) => {
          setDraft(Number(e.target.value));
          peek?.(Number(e.target.value));
        }}
        onPointerUp={commit}
        onKeyUp={commit}
      />
      <output>{draft} {unit}</output>
    </span>
  );
}

export function Colors({ value, change }: { value: string; change: (color: string) => void }) {
  return (
    <div className="swatches">
      {ISLAND_COLORS().map(([color, name]) => (
        <button
          key={color}
          type="button"
          title={name}
          aria-label={name}
          aria-pressed={value === color}
          className={color ? undefined : "by-theme"}
          style={color ? { background: color } : undefined}
          onClick={() => change(color)}
        />
      ))}
      <input type="color" aria-label={tr("Свой цвет", "Custom color")} title={tr("Свой цвет", "Custom color")} value={value || "#222222"} onChange={(e) => change(e.target.value)} />
    </div>
  );
}

/** Список имён программ: по одному на строку. */
export function Programs({ apps, change }: { apps: string[]; change: (apps: string[]) => void }) {
  const [text, setText] = useState(apps.join("\n"));
  const [running, setRunning] = useState<string[] | null>(null);
  useEffect(() => setText(apps.join("\n")), [apps.join("\n")]);
  const parse = (value: string) => value.split("\n").map((l) => l.trim().toLowerCase()).filter(Boolean);

  return (
    <div className="form-box programs">
      <textarea
        aria-label={tr("Список программ", "App list")}
        placeholder={linux ? "code\nfirefox" : "code.exe\nchrome.exe"}
        value={text}
        spellCheck={false}
        onChange={(e) => setText(e.target.value)}
        onBlur={() => change([...new Set(parse(text))])}
      />
      <button type="button" className="plain" onClick={() => void call("open_programs").then(setRunning)}>{tr("Выбрать из открытых ", "Choose from open apps ")}</button>
      {running?.filter((name) => !apps.includes(name)).map((name) => (
        <button key={name} type="button" className="plain" onClick={() => change([...apps, name])}>+ {name}</button>
      ))}
    </div>
  );
}

/** Строки списка из текстового поля: сохраняются, когда поле покидают. */
export function Lines({ label, value, placeholder, change }: { label: string; value: string[]; placeholder: string; change: (lines: string[]) => void }) {
  const [text, setText] = useState(value.join("\n"));
  useEffect(() => setText(value.join("\n")), [value.join("\n")]);
  return (
    <div className="form-box programs">
      <textarea aria-label={label} placeholder={placeholder} value={text} spellCheck={false} onChange={(e) => setText(e.target.value)} onBlur={() => change(text.split("\n").map((l) => l.trim()).filter(Boolean))} />
    </div>
  );
}

export function Folder({ label, value, change }: { label: string; value: string; change: (path: string) => void }) {
  const [text, setText] = useState(value);
  useEffect(() => setText(value), [value]);
  return (
    <Row title={label} note={tr("Полный путь. Пусто — обычная папка", "Full path. Leave empty for the default folder")} wide>
      <input className="path" aria-label={label} value={text} onChange={(e) => setText(e.target.value)} onBlur={() => change(text.trim())} />
    </Row>
  );
}
