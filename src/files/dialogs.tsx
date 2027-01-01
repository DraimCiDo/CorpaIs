import { tr } from "../i18n";
// Окошки поверх «Файлов»: вопрос, пароль, упаковка и много имён сразу. И меню.
import { FormEvent, ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { X } from "lucide-react";
import { call } from "../bridge";
import Select from "../Select";
import { Act, Entry, TAGS } from "./model";

export function Dialog({ title, children, action, danger, ready = true, go, close }: { title: string; children: ReactNode; action?: string; danger?: boolean; ready?: boolean; go?: () => void; close: () => void }) {
  const box = useRef<HTMLFormElement>(null);
  useEffect(() => {
    // Необратимое не должно случиться от лишнего Enter.
    const first = box.current?.querySelector<HTMLElement>("input") ?? box.current?.querySelector<HTMLElement>(danger ? "[data-cancel]" : "[type=submit]");
    first?.focus();
  }, []);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (ready) (go ?? close)();
  };
  return (
    <div className="fx-veil" onPointerDown={(e) => e.target === e.currentTarget && close()}>
      <form ref={box} className="fx-dialog" role="dialog" aria-modal aria-label={title} onSubmit={submit} onKeyDown={(e) => { e.stopPropagation(); if (e.key === "Escape") close(); }}>
        <h2>{title}</h2>
        {children}
        <footer>
          <button type="button" data-cancel className="tm-button" onClick={close}>{action ? tr("Отмена", "Cancel") : tr("Закрыть", "Close")}</button>
          {action && <button type="submit" className={danger ? "tm-button is-armed" : "tm-button is-main"} disabled={!ready}>{action}</button>}
        </footer>
      </form>
    </div>
  );
}

export function Password({ why, go, close }: { why: string; go: (password: string) => void; close: () => void }) {
  const [password, setPassword] = useState("");
  return (
    <Dialog title={tr("Пароль архива", "Archive password")} action={tr("Распаковать", "Extract")} ready={Boolean(password)} go={() => go(password)} close={close}>
      <p>{why}</p>
      <input type="password" autoComplete="off" value={password} aria-label={tr("Пароль", "Password")} onChange={(e) => setPassword(e.target.value)} />
    </Dialog>
  );
}

type Pack = Extract<Act, { what: "pack" }>;
export function PackDialog({ files, dir, stem, go, close }: { files: string[]; dir: string; stem: string; go: (act: Pack) => void; close: () => void }) {
  const [plan, setPlan] = useState({ stem, kind: "zip" as Pack["kind"], level: "normal" as Pack["level"], password: "" });
  return (
    <Dialog title={tr("Упаковать в архив", "Compress to archive")} action={tr("Упаковать", "Compress")} ready={Boolean(plan.stem.trim())} close={close} go={() => go({ what: "pack", files, dir, ...plan, password: plan.password || null })}>
      <label>{tr("Имя", "Name")}<input value={plan.stem} onChange={(e) => setPlan({ ...plan, stem: e.target.value })} /></label>
      <div className="fx-pair">
        <Select label={tr("Вид архива", "Archive format")} value={plan.kind} options={[["zip", tr("ZIP — откроется везде", "ZIP — widely supported")], ["7z", tr("7z — меньше размером", "7z — smaller files")]]} onChange={(kind) => setPlan({ ...plan, kind: kind as Pack["kind"] })} />
        <Select label={tr("Сжатие", "Compression")} value={plan.level} options={[["store", tr("Без сжатия", "No compression")], ["fast", tr("Быстро", "Fast")], ["normal", tr("Обычно", "Normal")], ["best", tr("Сильнее всего", "Maximum")]]} onChange={(level) => setPlan({ ...plan, level: level as Pack["level"] })} />
      </div>
      <label>{tr("Пароль, если нужен", "Password (optional)")}<input type="password" autoComplete="new-password" value={plan.password} onChange={(e) => setPlan({ ...plan, password: e.target.value })} /></label>
    </Dialog>
  );
}

export function NamesDialog({ entries, taken, go, close }: { entries: Entry[]; taken: string[]; go: (names: [string, string][]) => void; close: () => void }) {
  const [pattern, setPattern] = useState("* (#)");
  const [names, setNames] = useState<string[]>([]);
  const [error, setError] = useState("");
  useEffect(() => {
    let old = false;
    call("fx_names", { names: entries.map((e) => e.name), pattern, taken }).then(
      (made) => { if (!old) { setNames(made); setError(""); } },
      (e) => { if (!old) { setNames([]); setError(String(e)); } },
    );
    return () => void (old = true);
  }, [pattern]);
  return (
    <Dialog title={tr(`Переименовать: ${entries.length}`, `Rename: ${entries.length}`)} action={tr("Переименовать", "Rename")} ready={names.length > 0} close={close} go={() => go(entries.map((e, i) => [e.path, names[i]]))}>
      <input value={pattern} aria-label={tr("Образец имени", "Name pattern")} onChange={(e) => setPattern(e.target.value)} />
      <p><b>#</b>{tr(" — номер, ", "  — number, ")}<b>###</b>{tr(" — с нулями, ", "  — with leading zeros, ")}<b>*</b>{tr(" — старое имя. ", "  — old name. ")}<b>{tr("было > стало", "old > new")}</b>{tr(" заменяет часть имени.", "  replaces part of the name.")}</p>
      {error ? <p className="is-warning">{error}</p> : (
        <ul className="fx-names">{entries.slice(0, 200).map((e, i) => <li key={e.path}><span>{e.name}</span><span>{names[i]}</span></li>)}</ul>
      )}
    </Dialog>
  );
}

/** `colours` — строка меток: выбранная сейчас и что сделать. */
export type Choice = { name: string; keys?: string; danger?: boolean; off?: boolean; go: () => void } | { colours: number; pick: (tag: string | null) => void } | null;
export function Menu({ x, y, items, close }: { x: number; y: number; items: Choice[]; close: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState({ left: x, top: y });
  useLayoutEffect(() => {
    const { width, height } = box.current!.getBoundingClientRect();
    setAt({ left: Math.max(6, Math.min(x, innerWidth - width - 6)), top: Math.max(6, Math.min(y, innerHeight - height - 6)) });
    box.current!.focus();
  }, [x, y]);
  useEffect(() => {
    const outside = (e: Event) => !box.current?.contains(e.target as Node) && close();
    addEventListener("pointerdown", outside, true);
    addEventListener("blur", close);
    return () => {
      removeEventListener("pointerdown", outside, true);
      removeEventListener("blur", close);
    };
  }, []);
  const keys = (e: React.KeyboardEvent) => {
    e.stopPropagation();
    if (e.key === "Escape") return close();
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const all = [...box.current!.querySelectorAll<HTMLElement>("button:not(:disabled)")];
    const now = all.indexOf(document.activeElement as HTMLElement);
    all[(now + (e.key === "ArrowDown" ? 1 : now < 0 ? 0 : -1) + all.length) % all.length]?.focus();
  };
  return (
    <div ref={box} className="fx-menu" role="menu" tabIndex={-1} style={at} onKeyDown={keys} onContextMenu={(e) => e.preventDefault()}>
      {items.map((item, i) => item && "colours" in item ? (
        <div key="colours" className="fx-colours" role="group" aria-label={tr("Метка", "Tag")}>
          {TAGS.map((t, n) => <button key={t.key} role="menuitem" title={t.name} aria-label={tr(`Метка: ${t.name}`, `Tag: ${t.name}`)} aria-pressed={item.colours === n + 1} style={{ color: t.colour }} onClick={() => { close(); item.pick(item.colours === n + 1 ? null : t.key); }}><i /></button>)}
          <button role="menuitem" title={tr("Снять метку", "Remove tag")} aria-label={tr("Снять метку", "Remove tag")} disabled={!item.colours} onClick={() => { close(); item.pick(null); }}><X size={13} /></button>
        </div>
      ) : item ? (
        <button key={item.name} role="menuitem" className={item.danger ? "is-danger" : undefined} disabled={item.off} onClick={() => { close(); item.go(); }}>
          {item.name}{item.keys && <kbd>{item.keys}</kbd>}
        </button>
      ) : <hr key={i} />)}
    </div>
  );
}
