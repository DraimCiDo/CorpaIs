// Одинаковые файлы: группы, из которых один файл всегда остаётся.
import { useEffect, useMemo, useState } from "react";
import { call } from "../bridge";
import { bytes } from "../format";
import { newId, parentOf, nameOf } from "./model";
import { Same, extra, left } from "./groups";
import { when } from "./Pane";

const PAGE = 100;
const FILES = 50;
type Props = { folder: string; gone: ReadonlySet<string>; tick: number; show: (path: string) => void; remove: (paths: string[]) => void; onError: (text: string) => void };

export function Twins({ folder, gone, tick, show, remove, onError }: Props) {
  const [same, setSame] = useState<Same | null>(null);
  const [broken, setBroken] = useState("");
  const [ticked, setTicked] = useState<ReadonlySet<string>>(new Set());
  const [most, setMost] = useState(PAGE);

  useEffect(() => {
    const id = newId();
    let old = false;
    setSame(null);
    setBroken("");
    setTicked(new Set());
    call("fx_same", { id, folder }).then((s) => !old && setSame(s), (e) => !old && (setBroken(String(e)), onError(String(e))));
    return () => {
      old = true;
      void call("fx_stop", { id }).catch(() => {});
    };
  }, [folder, tick]);

  const groups = useMemo(() => left(same?.groups ?? [], gone), [same, gone]);
  const chosen = useMemo(() => groups.flatMap((g) => g.files.filter(([p]) => ticked.has(p)).map(([path]) => ({ path, size: g.size }))), [groups, ticked]);
  const toggle = (path: string) => setTicked((t) => {
    const next = new Set(t);
    if (!next.delete(path)) next.add(path);
    return next;
  });
  const waste = groups.reduce((sum, g) => sum + g.size * (g.files.length - 1), 0);
  return (
    <div className="fx-tool">
      <div className="fx-bar">
        <span>{!same ? broken || "Сравниваю файлы…" : `${groups.length ? `Групп: ${groups.length.toLocaleString("ru")}, лишнее занимает ${bytes(waste)}` : "Одинаковых файлов нет"}${same.part ? " · поиск остановлен, найдено не всё" : ""}`}</span>
        <button className="tm-button" disabled={!groups.length} title="В каждой группе останется самый старый файл" onClick={() => setTicked(new Set(extra(groups)))}>Отметить лишние</button>
        <button className="tm-button" disabled={!chosen.length} onClick={() => setTicked(new Set())}>Снять отметки</button>
        <button className="tm-button is-main" disabled={!chosen.length} onClick={() => remove(chosen.map((c) => c.path))}>Удалить{chosen.length > 0 && `: ${chosen.length} (${bytes(chosen.reduce((s, c) => s + c.size, 0))})`}</button>
      </div>
      <div className="tm-scroll fx-twins">
        {groups.slice(0, most).map((g) => {
          // Последний неотмеченный отметить нельзя.
          const free = g.files.filter(([p]) => !ticked.has(p)).length;
          return (
            <section key={g.files[0][0]}>
              <h2>{nameOf(g.files[0][0])}<small>{g.files.length} × {bytes(g.size)}</small></h2>
              {g.files.slice(0, FILES).map(([path, modified]) => (
                <label key={path}>
                  <input type="checkbox" checked={ticked.has(path)} disabled={!ticked.has(path) && free < 2} onChange={() => toggle(path)} />
                  <span title={path}>{nameOf(path)}<small>{parentOf(path)}</small></span>
                  <small>{when(modified)}</small>
                  <button className="link" onClick={(e) => { e.preventDefault(); show(path); }}>Показать</button>
                </label>
              ))}
              {g.files.length > FILES && <small>и ещё {g.files.length - FILES}</small>}
            </section>
          );
        })}
        {groups.length > most && <button className="tm-button" onClick={() => setMost(most + PAGE)}>Показать ещё</button>}
        {same && !groups.length && <p className="tm-empty">Сравниваются файлы от 100 КБ, кроме папок Windows и программ</p>}
      </div>
    </div>
  );
}
