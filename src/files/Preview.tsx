import { tr, language } from "../i18n";
// Предпросмотр: что внутри выделенного файла, папки или архива.
import { useEffect, useState } from "react";
import { File, Folder } from "lucide-react";
import { call } from "../bridge";
import { bytes } from "../format";
import { Entry, Peek, kindOf } from "./model";
import { when } from "./Pane";

export function Preview({ entries, unpack }: { entries: Entry[]; unpack: (entry: Entry) => void }) {
  const one = entries.length === 1 ? entries[0] : null;
  const [peek, setPeek] = useState<Peek | null>(null);
  const [error, setError] = useState("");
  const [size, setSize] = useState<[bytes: number, files: number] | "asked" | null>(null);
  const key = entries.map((e) => `${e.path}|${e.modified}`).join("\n");
  useEffect(() => {
    let old = false;
    setPeek(null);
    setError("");
    setSize(null);
    if (!one) return;
    // Пока листают стрелками, файлы не читаются.
    const timer = setTimeout(() => call("fx_peek", { path: one.path }).then((p) => !old && setPeek(p), (e) => !old && setError(String(e))), 120);
    return () => {
      old = true;
      clearTimeout(timer);
    };
  }, [key]);
  if (!entries.length) return <aside className="fx-peek"><p className="tm-empty">{tr("Выберите файл, чтобы увидеть, что внутри", "Select a file to see its contents")}</p></aside>;
  const count = () => {
    setSize("asked");
    call("fx_size", { paths: entries.map((e) => e.path) }).then(setSize, (e) => { setSize(null); setError(String(e)); });
  };
  const known = entries.every((e) => !e.dir);
  return (
    <aside className="fx-peek">
      {one && peek?.image && <img src={peek.image} alt="" />}
      {one && peek?.text != null && <pre>{peek.text}{peek.cut && "\n…"}</pre>}
      {one && peek?.items && (
        <ul>
          {peek.items.map((i, n) => <li key={n}>{i.dir ? <Folder size={13} /> : <File size={13} />}<span>{i.name}</span>{!i.dir && <small>{bytes(i.size)}</small>}</li>)}
          {peek.cut && <li><small>{tr("и ещё", "and more")}</small></li>}
          {!peek.items.length && <li><small>{tr("Внутри пусто", "Empty")}</small></li>}
        </ul>
      )}
      <h2>{one ? one.name : tr(`Выбрано: ${entries.length}`, `Selected: ${entries.length}`)}</h2>
      {error && <p className="is-warning">{error}</p>}
      {peek?.locked && <p className="is-warning">{tr("Архив закрыт паролем", "Password-protected archive")}</p>}
      <dl>
        {one && <><dt>{tr("Вид", "Type")}</dt><dd>{kindOf(one)}{peek && !one.dir && ` · ${peek.kind}`}</dd></>}
        <dt>{tr("Размер", "Size")}</dt>
        <dd>{Array.isArray(size) ? tr(`${bytes(size[0])}, файлов: ${size[1].toLocaleString(language())}`, `${bytes(size[0])}, files: ${size[1].toLocaleString(language())}`) : known ? bytes(entries.reduce((sum, e) => sum + e.size, 0)) : size === "asked" ? tr("Считаю…", "Calculating…") : <button className="tm-button" onClick={count}>{tr("Посчитать", "Calculate")}</button>}</dd>
        {one && <><dt>{tr("Изменён", "Modified")}</dt><dd>{when(one.modified)}</dd></>}
        {one && peek && <><dt>{tr("Создан", "Created")}</dt><dd>{when(peek.created)}</dd></>}
        {one?.away && <><dt>{tr("Где", "Location")}</dt><dd>{tr("Только в облаке", "Cloud only")}</dd></>}
      </dl>
      {one && peek?.archive && <button className="tm-button is-main" onClick={() => unpack(one)}>{tr("Распаковать сюда", "Extract here")}</button>}
    </aside>
  );
}
