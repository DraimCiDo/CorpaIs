// Две папки, которые должны совпадать: сравнение и синхронизация по кнопке.
import { useEffect, useState } from "react";
import { ArrowLeftRight, X } from "lucide-react";
import { call } from "../bridge";
import { bytes } from "../format";
import { newId } from "./model";
import { Compared, Couple as Pair, Diff, Synced, told } from "./pairs";
import { when } from "./Pane";

type Props = { left: string; right: string; onError: (text: string) => void; done: () => void };

export function Couple({ left, right, onError, done }: Props) {
  const [a, setA] = useState(left);
  const [b, setB] = useState(right);
  const [pairs, setPairs] = useState<Pair[]>([]);
  const [plan, setPlan] = useState<Compared | null>(null);
  const [busy, setBusy] = useState<"compare" | "sync" | null>(null);
  const [result, setResult] = useState<Synced | null>(null);

  const load = () => call("fx_pairs").then(setPairs, (e) => onError(String(e)));
  const change = (one: string, two: string) => {
    setA(one);
    setB(two);
    setPlan(null);
    setResult(null);
  };
  const compare = async (one = a, two = b) => {
    setBusy("compare");
    try {
      setPlan(await call("fx_compare", { id: newId(), a: one, b: two }));
    } catch (e) {
      setPlan(null);
      onError(String(e));
    }
    setBusy(null);
  };
  const sync = async (much: "ask" | "go" | "back") => {
    setBusy("sync");
    setResult(null);
    try {
      const out = await call("fx_sync", { id: newId(), a, b, much });
      setResult(out);
      if (out.ask === null) {
        done();
        await compare();
      }
    } catch (e) {
      onError(String(e));
    }
    setBusy(null);
    void load();
  };
  useEffect(() => {
    void load();
    if (left && right) void compare();
  }, []);

  const words: Record<Diff["what"], (d: Diff) => string> = {
    new: (d) => `скопировать ${d.on ? "вправо →" : "← влево"}`,
    newer: (d) => `обновить ${d.on ? "справа →" : "← слева"}`,
    folder: (d) => `создать папку ${d.on ? "справа" : "слева"}`,
    gone: (d) => `убрать ${d.on ? "справа" : "слева"}`,
    both: () => "изменён с обеих сторон: останутся оба",
    look: () => "сверить содержимое",
    odd: () => "папка и файл с одним именем: не трогать",
  };
  return (
    <div className="fx-tool">
      <form className="fx-bar" onSubmit={(e) => { e.preventDefault(); void compare(); }}>
        <input value={a} aria-label="Первая папка" placeholder="Первая папка" spellCheck={false} disabled={busy !== null} onChange={(e) => change(e.target.value, b)} />
        <ArrowLeftRight size={16} />
        <input value={b} aria-label="Вторая папка" placeholder="Вторая папка" spellCheck={false} disabled={busy !== null} onChange={(e) => change(a, e.target.value)} />
        <button type="submit" className="tm-button" disabled={!a.trim() || !b.trim() || busy !== null}>Сравнить</button>
        <button type="button" className="tm-button is-main" disabled={!plan?.rows.length || busy !== null || result?.ask != null} onClick={() => void sync("ask")}>Синхронизировать</button>
      </form>
      {result?.ask != null && (
        <div className="fx-ask" role="alertdialog" aria-label="Пропало много файлов">
          <p>С одной стороны пропало много файлов: {result.ask}. Убрать их и с другой или вернуть на место?</p>
          <button className="tm-button" onClick={() => setResult(null)}>Отмена</button>
          <button className="tm-button" disabled={busy !== null} onClick={() => void sync("back")}>Вернуть</button>
          <button className="tm-button is-armed" disabled={busy !== null} onClick={() => void sync("go")}>Убрать с обеих</button>
        </div>
      )}
      {result && result.ask === null && (
        <div className="fx-ask">
          <p>{told(result)}</p>
          {result.troubles.length > 0 && <ul>{result.troubles.map(([name, why]) => <li key={name}><b>{name}</b> {why}</li>)}{result.more > 0 && <li>и ещё {result.more}</li>}</ul>}
        </div>
      )}
      <div className="tm-scroll fx-diff">
        {busy ? <p className="tm-empty">{busy === "compare" ? "Сравниваю…" : "Синхронизирую…"}</p> : plan ? (
          <>
            <p className="fx-hint">{!plan.rows.length ? "Папки совпадают" : plan.known ? "Удалённое в одной папке уйдёт и из другой — в корзину, а если её нет, в папку «Удалено CorpaIs»" : "Первый раз: ничего не удаляется, недостающее копируется в обе стороны"}</p>
            {plan.rows.map((d) => (
              <div key={`${d.name}|${d.what}`} className={d.what === "gone" ? "is-gone" : undefined}><span title={d.name}>{d.name}</span><span>{words[d.what](d)}</span><small>{d.size > 0 ? bytes(d.size) : ""}</small></div>
            ))}
            {plan.cut && <p className="fx-hint">Показаны первые {plan.rows.length.toLocaleString("ru")}</p>}
          </>
        ) : !pairs.length && <p className="tm-empty">Укажите две папки или откройте их в двух панелях (F6)</p>}
        {pairs.length > 0 && !busy && (
          <section>
            <h2>Уже синхронизировались</h2>
            {pairs.map((p) => (
              <div key={p.id} className="fx-couple">
                <button onClick={() => { change(p.paths[0], p.paths[1]); void compare(p.paths[0], p.paths[1]); }}><span>{p.paths[0]}</span><ArrowLeftRight size={13} /><span>{p.paths[1]}</span></button>
                <small>{p.last ? when(p.last * 1000) : "не до конца"}</small>
                <button className="is-small" aria-label="Забыть пару" title="Забыть пару. Папки не изменятся" onClick={() => void call("fx_pair_forget", { id: p.id }).then(load, (e) => onError(String(e)))}><X size={13} /></button>
              </div>
            ))}
          </section>
        )}
      </div>
    </div>
  );
}
