// Передача через интернет: отдать файлы по коду и забрать чужие.
import { useEffect, useState } from "react";
import { Check, Copy, Download, Upload, X } from "lucide-react";
import { call, subscribe } from "../bridge";
import { Table, isBusy, looksLikeCode, said } from "./transfer";

const TICK = 700;
type Props = { onError: (text: string) => void; show: (path: string) => void };

export function Transfers({ onError, show }: Props) {
  const [table, setTable] = useState<Table | null>(null);
  const [code, setCode] = useState("");
  const [into, setInto] = useState<string | null>(null);
  const [copied, setCopied] = useState<number | null>(null);
  const [forgets, setForgets] = useState<string | null>(null);

  const load = () => call("fx_away").then((t) => {
    setTable(t);
    setInto((now) => now ?? t.into ?? "");
  }, (e) => onError(String(e)));
  useEffect(() => {
    void load();
    return subscribe("fx-away", () => void load());
  }, []);
  // Числа меняются сами, только пока что-то идёт и окно видно.
  const busy = table?.ways.some(isBusy) ?? false;
  useEffect(() => {
    if (!busy) return;
    const timer = setInterval(() => !document.hidden && void load(), TICK);
    return () => clearInterval(timer);
  }, [busy]);

  const run = (what: Promise<unknown>) => what.catch((e) => onError(String(e))).then(load);
  const get = () => run(call("fx_away_get", { code, into: into ?? "" }).then(() => setCode("")));
  const copy = (id: number, text: string) => call("copy_text", { text }).then(() => {
    setCopied(id);
    setTimeout(() => setCopied(null), 1500);
  }, (e) => onError(String(e)));

  return (
    <div className="fx-tool">
      <form className="fx-bar" onSubmit={(e) => { e.preventDefault(); void get(); }}>
        <input value={code} aria-label="Код" placeholder="Код: 7K2M-9QXD-4TRB-HW3E" spellCheck={false} autoComplete="off" onChange={(e) => setCode(e.target.value)} />
        <input value={into ?? ""} aria-label="Папка для полученного" placeholder="Папка для полученного" spellCheck={false} onChange={(e) => setInto(e.target.value)} />
        <button type="submit" className="tm-button is-main" disabled={!looksLikeCode(code) || !into?.trim()}>Получить</button>
      </form>
      <div className="tm-scroll fx-ways">
        {table?.ways.map((w) => (
          <article key={w.id} className={w.stage === "failed" ? "is-failed" : undefined}>
            {w.sends ? <Upload size={18} /> : <Download size={18} />}
            <div>
              <b title={w.name}>{w.name}</b>
              <small>{said(w)}</small>
              {(w.stage === "goes" || w.stage === "line" || w.stage === "looks") && w.total > 0 && <progress value={w.done / w.total} aria-label="Передано" />}
              {w.code && (
                <p className="fx-code">
                  <code>{w.code}</code>
                  <button className="tm-button" onClick={() => void copy(w.id, w.code!)}>{copied === w.id ? <Check size={14} /> : <Copy size={14} />}{copied === w.id ? "Скопирован" : "Скопировать"}</button>
                </p>
              )}
            </div>
            {w.made.length > 0 && <button className="tm-button" onClick={() => show(w.made[0])}>Показать</button>}
            {w.stage !== "done" && w.stage !== "failed"
              ? <button className="tm-button" title={w.sends ? "Код перестанет действовать" : "Полученное останется, потом можно продолжить"} onClick={() => void run(call("fx_away_end", { id: w.id }))}>Остановить</button>
              : <button className="is-small" aria-label="Убрать из списка" title={w.sends ? "Убрать. Код перестанет действовать" : "Убрать из списка"} onClick={() => void run(call("fx_away_end", { id: w.id }))}><X size={14} /></button>}
          </article>
        ))}
        {table && table.rest.length > 0 && <h2>Не закончено</h2>}
        {table?.rest.map((r) => (
          <article key={r.id}>
            {r.sends ? <Upload size={18} /> : <Download size={18} />}
            <div>
              <b title={r.name}>{r.name}</b>
              <small>{forgets === r.id ? (r.sends ? "Прежний код перестанет действовать. Ваши файлы останутся" : "Полученная часть удалится") : `${r.sends ? "Отдано" : "Получено"}: ${r.percent} %`}</small>
            </div>
            {forgets === r.id ? (
              <>
                <button className="tm-button" onClick={() => setForgets(null)}>Отмена</button>
                <button className="tm-button is-armed" onClick={() => { setForgets(null); void run(call("fx_away_forget", { id: r.id })); }}>Забыть</button>
              </>
            ) : (
              <>
                <button className="tm-button" onClick={() => setForgets(r.id)}>Забыть…</button>
                <button className="tm-button is-main" onClick={() => void run(call("fx_away_again", { id: r.id }))}>Продолжить</button>
              </>
            )}
          </article>
        ))}
        {table && !table.ways.length && !table.rest.length && (
          <p className="tm-empty">Чтобы отдать файлы, щёлкните по ним правой кнопкой и выберите «Передать через интернет». Появится код: у кого он есть, тот и заберёт файлы в своём CorpaIs.</p>
        )}
        <p className="fx-hint">Файлы идут напрямую и зашифрованы. Если напрямую не выходит, их переправляет посредник, но прочитать не может. Оба компьютера должны быть включены.</p>
      </div>
    </div>
  );
}
