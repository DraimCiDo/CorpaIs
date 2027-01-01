import { tr, language } from "../i18n";
// История нагрузки: столбики по дням и программы за выбранный день или за месяц.
import { useEffect, useMemo, useState } from "react";
import { X } from "lucide-react";
import { call, subscribe } from "../bridge";
import { AppIcon } from "../dock/AppIcon";
import { bytes } from "../format";
import type { Settings } from "../settings";
import { Choice } from "../window/controls";
import { By, History, Net, barsOf, dateOf, rowsOf, spent, topOf, topRows } from "./history";
import { Head, PageProps, Sure } from "./parts";

const TITLES = (): [By, string][] => [["cpu", tr("Процессор", "CPU")], ["io", tr("Чтение и запись", "Read and write")], ["net", tr("Сеть", "Network")]];
/** Больше строк человек не просматривает, а окну они в тягость. */
const MOST = 200;

export function Past({ onError, settings, save }: PageProps & { settings: Settings; save: (change: Partial<Settings>) => unknown }) {
  const [history, setHistory] = useState<History | null>(null);
  const [nets, setNets] = useState<Record<string, Net>>({});
  const [asking, setAsking] = useState<string[]>([]);
  const [by, setBy] = useState<By>("cpu");
  const [day, setDay] = useState<number | null>(null);
  const [app, setApp] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const on = settings.loadHistory;

  const askNet = (which: number | null) => {
    const id = String(which);
    if (asking.includes(id)) return;
    setAsking((all) => [...all, id]);
    void call("tm_history_net", { day: which }).catch((e) => onError(String(e))).finally(() => setAsking((all) => all.filter((x) => x !== id)));
  };
  const refresh = () => {
    setNets({});
    return call("tm_history").then(setHistory, (e) => onError(String(e)));
  };
  useEffect(() => void refresh(), [on]);
  useEffect(() => subscribe<Net>("tm-net", (net) => setNets((all) => ({ ...all, [String(net.day)]: net }))), []);
  // Windows собирает эти числа секундами: спрашиваем, только когда их хотят видеть.
  useEffect(() => {
    if (!history || by !== "net") return;
    for (const which of new Set([null, day])) if (!nets[String(which)]) askNet(which);
  }, [history, by, day]);

  const net = nets[String(day)] ?? null;
  const rows = useMemo(() => (history ? topRows(rowsOf(history, net, day), by, query) : []), [history, net, day, by, query]);
  if (!history) return <><Head title={tr("История", "History")} /><p className="tm-empty">{tr("Читаю историю…", "Reading history…")}</p></>;

  // Сеть по дням Windows отдаёт одним числом, без программ.
  const chosen = by === "net" ? null : app;
  const bars = barsOf(history, nets.null ?? null, by, chosen);
  const { top, text } = topOf(bars, by, history.processors, chosen !== null);
  const amount = (value: number) => (by === "cpu" ? spent(value, history.processors) : bytes(value));
  const date = (d: number) => dateOf(history, d).toLocaleDateString(language(), { weekday: "short", day: "numeric", month: "long" });
  const most = rows[0]?.[by] ?? 1;
  const name = chosen === null ? "" : history.apps.find((a) => a.key === chosen)?.name;
  const waits = by === "net" && asking.includes(String(day));

  return (
    <>
      <Head title={tr("История", "History")} note={tr("30 дней", "30 days")} query={query} setQuery={setQuery} placeholder={tr("Программа", "App")} refresh={refresh}>
        <Choice value={by} options={TITLES()} change={setBy} />
      </Head>
      <div className="tm-scroll">
        {!on && (
          <div className="tm-card tm-switch">
            <span>{tr("История не ведётся", "History is disabled")}<small>{tr("Раз в минуту записывается, сколько процессор и диск заняла каждая программа. Всё остаётся на этом компьютере.", "CPU and disk usage per app is recorded once a minute. Everything stays on this computer.")}</small></span>
            <button className="tm-button is-main" onClick={() => save({ loadHistory: true })}>{tr("Включить", "Enable")}</button>
          </div>
        )}
        <figure className="tm-graph tm-past">
          <figcaption>
            <b>{day === null ? tr("За 30 дней", "Last 30 days") : date(day)}</b>
            <span><strong>{amount(day === null ? bars.reduce((a, b) => a + b, 0) : bars[day])}</strong></span>
            {name && <button className="tm-button" onClick={() => setApp(null)} title={tr("Показать все программы", "Show all apps")}>{name}<X size={13} /></button>}
            {day !== null && <button className="tm-button" onClick={() => setDay(null)} title={tr("Показать все дни", "Show all days")}>{tr("Все дни", "All days")}<X size={13} /></button>}
            <small>{text}</small>
          </figcaption>
          <div className="tm-bars">
            {bars.map((v, i) => (
              <button key={i} aria-pressed={i === day} aria-label={`${date(i)}: ${amount(v)}`} title={`${date(i)}: ${v ? amount(v) : tr("нет записей", "no records")}`} onClick={() => setDay(i === day ? null : i)}>
                <i style={{ height: v ? `max(2px, ${(v / top) * 100}%)` : 0 }} />
              </button>
            ))}
          </div>
          <footer><span>{date(0)}</span><span>{tr("сегодня", "today")}</span></footer>
        </figure>
        {rows.slice(0, MOST).map((r) => (
          <button key={r.key} className="tm-row tm-used" aria-pressed={r.key === app} onClick={() => setApp(r.key === app ? null : r.key)}>
            <AppIcon app="" exe={r.path} size={22} />
            <span title={r.path || r.name}><b>{r.name}</b><i style={{ width: `${Math.max(0.5, (r[by] / most) * 100)}%` }} /></span>
            <span>{amount(r[by])}</span>
          </button>
        ))}
        {!rows.length && <p className="tm-empty">{waits ? tr("Windows собирает сведения о сети…", "Windows is collecting network data…") : query ? tr("Такой программы нет", "No matching apps") : tr("За это время записей нет", "No records for this period")}</p>}
        {on && (
          <footer className="tm-foot">
            <small>{tr("Ведётся с ", "Recording since ")}{new Date(history.since).toLocaleDateString(language())}. {by === "net" ? tr("Сеть считает сама Windows.", "Windows records network usage itself.") : tr("Видны и программы, которые работали раньше: Windows помнит их с запуска.", "Previously active apps are included: Windows remembers them since startup.")}</small>
            <button className="tm-button" onClick={() => save({ loadHistory: false })}>{tr("Не вести", "Disable recording")}</button>
            <Sure ask={tr("Точно стереть?", "Delete history permanently?")} go={() => void call("tm_history_clear").then(refresh, (e) => onError(String(e)))}>{tr("Стереть", "Clear")}</Sure>
          </footer>
        )}
      </div>
    </>
  );
}
