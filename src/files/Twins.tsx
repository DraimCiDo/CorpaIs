import { tr, language } from "../i18n";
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
        <span>{!same ? broken || tr("Сравниваю файлы…", "Comparing files…") : `${groups.length ? tr(`Групп: ${groups.length.toLocaleString(language())}, лишнее занимает ${bytes(waste)}`, `Groups: ${groups.length.toLocaleString(language())}, duplicates take up ${bytes(waste)}`) : tr("Одинаковых файлов нет", "No duplicate files")}${same.part ? tr(" · поиск остановлен, найдено не всё", " · search stopped, partial results") : ""}`}</span>
        <button className="tm-button" disabled={!groups.length} title={tr("В каждой группе останется самый старый файл", "The oldest file in each group will remain")} onClick={() => setTicked(new Set(extra(groups)))}>{tr("Отметить лишние", "Select duplicates")}</button>
        <button className="tm-button" disabled={!chosen.length} onClick={() => setTicked(new Set())}>{tr("Снять отметки", "Clear selection")}</button>
        <button className="tm-button is-main" disabled={!chosen.length} onClick={() => remove(chosen.map((c) => c.path))}>{tr("Удалить", "Delete")}{chosen.length > 0 && `: ${chosen.length} (${bytes(chosen.reduce((s, c) => s + c.size, 0))})`}</button>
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
                  <button className="link" onClick={(e) => { e.preventDefault(); show(path); }}>{tr("Показать", "Show")}</button>
                </label>
              ))}
              {g.files.length > FILES && <small>{tr(`и ещё ${g.files.length - FILES}`, `and ${g.files.length - FILES} more`)}</small>}
            </section>
          );
        })}
        {groups.length > most && <button className="tm-button" onClick={() => setMost(most + PAGE)}>{tr("Показать ещё", "Show more")}</button>}
        {same && !groups.length && <p className="tm-empty">{tr("Сравниваются файлы от 100 КБ, кроме папок Windows и программ", "Files of at least 100 KB are compared, excluding Windows and program folders")}</p>}
      </div>
    </div>
  );
}
