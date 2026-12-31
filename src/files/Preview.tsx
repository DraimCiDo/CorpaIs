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
  if (!entries.length) return <aside className="fx-peek"><p className="tm-empty">Выберите файл, чтобы увидеть, что внутри</p></aside>;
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
          {peek.cut && <li><small>и ещё</small></li>}
          {!peek.items.length && <li><small>Внутри пусто</small></li>}
        </ul>
      )}
      <h2>{one ? one.name : `Выбрано: ${entries.length}`}</h2>
      {error && <p className="is-warning">{error}</p>}
      {peek?.locked && <p className="is-warning">Архив закрыт паролем</p>}
      <dl>
        {one && <><dt>Вид</dt><dd>{kindOf(one)}{peek && !one.dir && ` · ${peek.kind}`}</dd></>}
        <dt>Размер</dt>
        <dd>{Array.isArray(size) ? `${bytes(size[0])}, файлов: ${size[1].toLocaleString("ru")}` : known ? bytes(entries.reduce((sum, e) => sum + e.size, 0)) : size === "asked" ? "Считаю…" : <button className="tm-button" onClick={count}>Посчитать</button>}</dd>
        {one && <><dt>Изменён</dt><dd>{when(one.modified)}</dd></>}
        {one && peek && <><dt>Создан</dt><dd>{when(peek.created)}</dd></>}
        {one?.away && <><dt>Где</dt><dd>Только в облаке</dd></>}
      </dl>
      {one && peek?.archive && <button className="tm-button is-main" onClick={() => unpack(one)}>Распаковать сюда</button>}
    </aside>
  );
}
