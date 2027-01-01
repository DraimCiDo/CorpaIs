import { tr, language } from "../i18n";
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
    new: (d) => tr(`скопировать ${d.on ? tr("вправо →", "to right →") : tr("← влево", "← to left")}`, `copy ${d.on ? tr("вправо →", "to right →") : tr("← влево", "← to left")}`),
    newer: (d) => tr(`обновить ${d.on ? tr("справа →", "on right →") : tr("← слева", "← on left")}`, `update ${d.on ? tr("справа →", "on right →") : tr("← слева", "← on left")}`),
    folder: (d) => tr(`создать папку ${d.on ? tr("справа", "on right") : tr("слева", "on left")}`, `create folder ${d.on ? tr("справа", "on right") : tr("слева", "on left")}`),
    gone: (d) => tr(`убрать ${d.on ? tr("справа", "on right") : tr("слева", "on left")}`, `remove ${d.on ? tr("справа", "on right") : tr("слева", "on left")}`),
    both: () => tr("изменён с обеих сторон: останутся оба", "changed on both sides: keep both"),
    look: () => tr("сверить содержимое", "compare contents"),
    odd: () => tr("папка и файл с одним именем: не трогать", "folder and file with the same name: leave untouched"),
  };
  return (
    <div className="fx-tool">
      <form className="fx-bar" onSubmit={(e) => { e.preventDefault(); void compare(); }}>
        <input value={a} aria-label={tr("Первая папка", "First folder")} placeholder={tr("Первая папка", "First folder")} spellCheck={false} disabled={busy !== null} onChange={(e) => change(e.target.value, b)} />
        <ArrowLeftRight size={16} />
        <input value={b} aria-label={tr("Вторая папка", "Second folder")} placeholder={tr("Вторая папка", "Second folder")} spellCheck={false} disabled={busy !== null} onChange={(e) => change(a, e.target.value)} />
        <button type="submit" className="tm-button" disabled={!a.trim() || !b.trim() || busy !== null}>{tr("Сравнить", "Compare")}</button>
        <button type="button" className="tm-button is-main" disabled={!plan?.rows.length || busy !== null || result?.ask != null} onClick={() => void sync("ask")}>{tr("Синхронизировать", "Sync")}</button>
      </form>
      {result?.ask != null && (
        <div className="fx-ask" role="alertdialog" aria-label={tr("Пропало много файлов", "Many files are missing")}>
          <p>{tr("С одной стороны пропало много файлов: ", "Many files disappeared on one side: ")}{result.ask}{tr(". Убрать их и с другой или вернуть на место?", ". Remove them from the other side or restore them?")}</p>
          <button className="tm-button" onClick={() => setResult(null)}>{tr("Отмена", "Cancel")}</button>
          <button className="tm-button" disabled={busy !== null} onClick={() => void sync("back")}>{tr("Вернуть", "Restore")}</button>
          <button className="tm-button is-armed" disabled={busy !== null} onClick={() => void sync("go")}>{tr("Убрать с обеих", "Remove from both")}</button>
        </div>
      )}
      {result && result.ask === null && (
        <div className="fx-ask">
          <p>{told(result)}</p>
          {result.troubles.length > 0 && <ul>{result.troubles.map(([name, why]) => <li key={name}><b>{name}</b> {why}</li>)}{result.more > 0 && <li>{tr(`и ещё ${result.more}`, `and ${result.more} more`)}</li>}</ul>}
        </div>
      )}
      <div className="tm-scroll fx-diff">
        {busy ? <p className="tm-empty">{busy === "compare" ? tr("Сравниваю…", "Comparing…") : tr("Синхронизирую…", "Syncing…")}</p> : plan ? (
          <>
            <p className="fx-hint">{!plan.rows.length ? tr("Папки совпадают", "Folders match") : plan.known ? tr("Удалённое в одной папке уйдёт и из другой — в корзину, а если её нет, в папку «Удалено CorpaIs»", "Files removed from one folder will also go to the Recycle Bin from the other; if unavailable, to the “Удалено CorpaIs” recovery folder") : tr("Первый раз: ничего не удаляется, недостающее копируется в обе стороны", "First sync: nothing is deleted; missing files are copied in both directions")}</p>
            {plan.rows.map((d) => (
              <div key={`${d.name}|${d.what}`} className={d.what === "gone" ? "is-gone" : undefined}><span title={d.name}>{d.name}</span><span>{words[d.what](d)}</span><small>{d.size > 0 ? bytes(d.size) : ""}</small></div>
            ))}
            {plan.cut && <p className="fx-hint">{tr("Показаны первые ", "Showing the first ")}{plan.rows.length.toLocaleString(language())}</p>}
          </>
        ) : !pairs.length && <p className="tm-empty">{tr("Укажите две папки или откройте их в двух панелях (F6)", "Choose two folders or open them in two panes (F6)")}</p>}
        {pairs.length > 0 && !busy && (
          <section>
            <h2>{tr("Уже синхронизировались", "Previously synced")}</h2>
            {pairs.map((p) => (
              <div key={p.id} className="fx-couple">
                <button onClick={() => { change(p.paths[0], p.paths[1]); void compare(p.paths[0], p.paths[1]); }}><span>{p.paths[0]}</span><ArrowLeftRight size={13} /><span>{p.paths[1]}</span></button>
                <small>{p.last ? when(p.last * 1000) : tr("не до конца", "incomplete")}</small>
                <button className="is-small" aria-label={tr("Забыть пару", "Forget pair")} title={tr("Забыть пару. Папки не изменятся", "Forget pair. The folders will not change")} onClick={() => void call("fx_pair_forget", { id: p.id }).then(load, (e) => onError(String(e)))}><X size={13} /></button>
              </div>
            ))}
          </section>
        )}
      </div>
    </div>
  );
}
