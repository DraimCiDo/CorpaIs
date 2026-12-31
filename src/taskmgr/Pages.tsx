// Остальные страницы: автозагрузка, службы, задания, соединения, диски и кто держит файл.
import { useEffect, useMemo, useRef, useState } from "react";
import { FileSearch, FolderSearch, TriangleAlert } from "lucide-react";
import { call, onFileDrag } from "../bridge";
import { AppIcon } from "../dock/AppIcon";
import { bytes } from "../format";
import Select from "../Select";
import { usePoll } from "../usePoll";
import { Choice, Toggle } from "../window/controls";
import { DiskInfo, Holder, Scheduled, Service, Socket, StartupEntry, wallTime } from "./model";
import { Column, Head, PageProps, Sure, Table, has, useAct, useList } from "./parts";

const PLACE: Record<string, string> = { mine: "Только вы", myFolder: "Только вы, папка", all: "Все", all32: "Все", allFolder: "Все, папка" };

/** Подпись проверяется не мгновенно: строка ждёт её сама. */
function Signed({ path }: { path: string }) {
  const [text, setText] = useState("");
  useEffect(() => {
    let gone = false;
    void call("tm_signed", { path }).then((t) => !gone && setText(t), () => {});
    return () => void (gone = true);
  }, [path]);
  return <small title={text}>{text}</small>;
}

export function Startup({ onError }: PageProps) {
  const [query, setQuery] = useState("");
  const { list, refresh } = useList(() => call("tm_startup"), onError);
  const { act, busy } = useAct(onError, refresh);
  const rows = list?.filter((e) => has(query, e.title, e.name, e.command)) ?? null;
  const columns: Column<StartupEntry>[] = [
    { id: "title", title: "Программа", width: "minmax(180px, 1.2fr)", value: (e) => e.title, cell: (e) => <span className="tm-two"><AppIcon app="" exe={e.missing ? "" : e.program} size={22} /><span><b>{e.title}</b>{e.missing ? <small className="is-warning">Файла уже нет</small> : <Signed path={e.program} />}</span></span> },
    { id: "command", title: "Команда", width: "minmax(0, 1.6fr)", value: (e) => e.command, cell: (e) => <small title={e.command}>{e.command}</small> },
    { id: "place", title: "Для кого", width: "130px", value: (e) => PLACE[e.place], cell: (e) => PLACE[e.place] },
    { id: "on", title: "Включена", width: "90px", value: (e) => Number(!e.on), cell: (e) => <Toggle label={e.title} on={e.on} disabled={busy} change={(on) => void act({ what: "startup", place: e.place, name: e.name, on })} /> },
  ];
  return (
    <>
      <Head title="Автозагрузка" note={list ? `включено ${list.filter((e) => e.on).length} из ${list.length}` : undefined} query={query} setQuery={setQuery} refresh={refresh} />
      <Table rows={rows} columns={columns} id={(e) => `${e.place}|${e.name}`} first="title" empty="Вместе с Windows ничего не запускается" />
    </>
  );
}

const STATE = { running: "Работает", stopped: "Остановлена", between: "Меняется" };
const STARTS = [["automatic", "Сразу"], ["late", "С задержкой"], ["byHand", "По требованию"], ["off", "Отключена"]] as const;

export function Services({ onError }: PageProps) {
  const [query, setQuery] = useState("");
  const [show, setShow] = useState<"all" | "running" | "stopped">("all");
  const { list, refresh } = useList(() => call("tm_services"), onError);
  // Windows отвечает раньше, чем служба запустилась или остановилась.
  const { act, busy } = useAct(onError, async () => {
    await new Promise((done) => setTimeout(done, 700));
    await refresh();
  });
  const rows = list?.filter((s) => (show === "all" || (s.state === "stopped") === (show === "stopped")) && has(query, s.title, s.name, s.pid ? String(s.pid) : "")) ?? null;
  const columns: Column<Service>[] = [
    { id: "title", title: "Служба", width: "minmax(200px, 1fr)", value: (s) => s.title, cell: (s) => <span className="tm-two"><span><b title={s.title}>{s.title}</b><small>{s.name}{s.pid > 0 && ` · процесс ${s.pid}`}</small></span></span> },
    { id: "state", title: "Состояние", width: "110px", value: (s) => STATE[s.state], cell: (s) => <span className={s.state === "running" ? "tm-state is-on" : "tm-state"}>{STATE[s.state]}</span> },
    { id: "start", title: "Запуск", width: "150px", value: (s) => s.start, cell: (s) => s.needed || !STARTS.some((x) => x[1] === s.start)
      ? s.start
      : <Select className="tm-select" label={`Запуск: ${s.title}`} enabled={!busy} value={STARTS.find((x) => x[1] === s.start)![0]} options={STARTS} onChange={(start) => void act({ what: "serviceStart", name: s.name, start })} /> },
    { id: "do", title: "", width: "210px", cell: (s) => s.needed ? <small>Нужна Windows</small> : (
      <span className="tm-actions">
        {s.state === "stopped"
          ? <button className="tm-button" disabled={busy || s.start === "Отключена"} onClick={() => void act({ what: "service", name: s.name, run: "start" })}>Запустить</button>
          : <>
            <Sure disabled={busy} go={() => void act({ what: "service", name: s.name, run: "stop" })}>Остановить</Sure>
            <Sure disabled={busy} go={() => void act({ what: "service", name: s.name, run: "restart" })}>Перезапуск</Sure>
          </>}
      </span>
    ) },
  ];
  return (
    <>
      <Head title="Службы" note={list ? `работают ${list.filter((s) => s.state === "running").length} из ${list.length}` : undefined} query={query} setQuery={setQuery} refresh={refresh}>
        <Choice value={show} options={[["all", "Все"], ["running", "Работают"], ["stopped", "Остановлены"]]} change={setShow} />
      </Head>
      <Table rows={rows} columns={columns} id={(s) => s.name} first="title" empty="Таких служб нет" />
    </>
  );
}

export function Tasks({ onError }: PageProps) {
  const [query, setQuery] = useState("");
  const [whose, setWhose] = useState<"apps" | "windows">("apps");
  const { list, refresh } = useList(() => call("tm_tasks"), onError);
  const { act, busy } = useAct(onError, refresh);
  const rows = list?.filter((t) => t.windows === (whose === "windows") && has(query, t.path, t.program)) ?? null;
  const columns: Column<Scheduled>[] = [
    { id: "name", title: "Задание", width: "minmax(200px, 1fr)", value: (t) => t.name, cell: (t) => <span className="tm-two">{t.program && <AppIcon app="" exe={t.program} size={22} />}<span><b title={t.path}>{t.name}</b><small title={t.program ?? t.path}>{t.program ?? t.path}</small></span></span> },
    { id: "next", title: "Следующий запуск", width: "160px", value: (t) => t.next ?? 0, cell: (t) => (t.runs ? "Выполняется" : wallTime(t.next)) },
    { id: "last", title: "Последний", width: "160px", value: (t) => t.last ?? 0, cell: (t) => <span className="tm-two"><span>{wallTime(t.last)}{t.last !== null && t.result !== 0 && !t.runs && <small>Код {`0x${(t.result >>> 0).toString(16).toUpperCase()}`}</small>}</span></span> },
    { id: "on", title: "Включено", width: "90px", value: (t) => Number(!t.on), cell: (t) => <Toggle label={t.name} on={t.on} disabled={busy} change={(on) => void act({ what: "task", path: t.path, on })} /> },
    { id: "do", title: "", width: "110px", cell: (t) => <Sure disabled={busy || !t.on || t.runs} go={() => void act({ what: "runTask", path: t.path })}>Запустить</Sure> },
  ];
  return (
    <>
      <Head title="Задания" note={rows ? String(rows.length) : undefined} query={query} setQuery={setQuery} refresh={refresh}>
        <Choice value={whose} options={[["apps", "Программ"], ["windows", "Windows"]]} change={setWhose} />
      </Head>
      <Table rows={rows} columns={columns} id={(t) => t.path} first="name" empty="Заданий нет" />
    </>
  );
}

const LINK = { listening: "Ждёт", connected: "Соединено", passing: "Меняется", open: "Открыт" };

export function Connections({ onError, active }: PageProps & { active: boolean }) {
  const [query, setQuery] = useState("");
  const [show, setShow] = useState<"links" | "ports">("links");
  const [list, setList] = useState<Socket[] | null>(null);
  const refresh = () => call("tm_sockets").then(setList, (e) => onError(String(e)));
  usePoll(refresh, 3000, active);
  const { act, busy } = useAct(onError, refresh);
  const rows = list?.filter((s) => (s.remote !== null) === (show === "links") && has(query, s.name, s.path, s.local, s.remote, String(s.pid))) ?? null;
  const columns: Column<Socket>[] = [
    { id: "name", title: "Программа", width: "minmax(180px, 1fr)", value: (s) => s.name, cell: (s) => <span className="tm-two"><AppIcon app="" exe={s.path} size={18} /><b title={s.path}>{s.name}</b><small>{s.pid}</small></span> },
    { id: "kind", title: "Вид", width: "60px", value: (s) => (s.tcp ? "TCP" : "UDP"), cell: (s) => (s.tcp ? "TCP" : "UDP") },
    { id: "local", title: "Здесь", width: "minmax(0, .8fr)", value: (s) => s.local, cell: (s) => <span title={s.local}>{s.local}</span> },
    ...(show === "links" ? [{ id: "remote", title: "Там", width: "minmax(0, .8fr)", value: (s: Socket) => s.remote ?? "", cell: (s: Socket) => <span title={s.remote ?? ""}>{s.remote}</span> }] : []),
    { id: "state", title: "Состояние", width: "110px", value: (s) => LINK[s.state], cell: (s) => LINK[s.state] },
    // Windows умеет рвать только такие.
    ...(show === "links" ? [{ id: "do", title: "", width: "110px", cell: (s: Socket) => s.tcp && s.state === "connected" && !s.local.startsWith("[") && <Sure disabled={busy} go={() => void act({ what: "cut", local: s.local, remote: s.remote! })}>Разорвать</Sure> }] : []),
  ];
  return (
    <>
      <Head title="Соединения" note={rows ? String(rows.length) : undefined} query={query} setQuery={setQuery} placeholder="Программа, адрес или порт">
        <Choice value={show} options={[["links", "Соединения"], ["ports", "Открытые порты"]]} change={setShow} />
      </Head>
      <Table key={show} rows={rows} columns={columns} id={(s) => `${s.tcp}|${s.local}|${s.remote}|${s.pid}`} first="name" empty="Ничего нет" />
    </>
  );
}

export function Holders({ onError }: PageProps) {
  const [query, setQuery] = useState("");
  const [found, setFound] = useState<{ rows: Holder[]; cut: boolean } | null>(null);
  const [asked, setAsked] = useState("");
  const [waits, setWaits] = useState(false);
  const last = useRef(0);
  const look = (what: string) => {
    const wanted = what.trim();
    if (!wanted) return Promise.resolve();
    const turn = ++last.current;
    setWaits(true);
    return call("tm_holders", { query: wanted }).then(
      (answer) => turn === last.current && (setFound(answer), setAsked(wanted)),
      (e) => onError(String(e)),
    ).finally(() => turn === last.current && setWaits(false));
  };
  const take = (path: string) => {
    setQuery(path);
    void look(path);
  };
  const { act, busy } = useAct(onError, () => look(asked));
  // Файл можно просто бросить на окно.
  useEffect(() => onFileDrag((e) => e.type === "drop" && e.paths[0] && take(e.paths[0])), []);
  const pick = (folder: boolean) => void call("tm_pick", { folder }).then((path) => path && take(path), (e) => onError(String(e)));
  return (
    <>
      <Head title="Кто держит файл" />
      <form className="tm-ask" onSubmit={(e) => { e.preventDefault(); void look(query); }}>
        <label className="tm-find"><FileSearch size={15} /><input type="search" value={query} placeholder="Путь или часть имени файла" aria-label="Путь или часть имени файла" onChange={(e) => setQuery(e.target.value)} /></label>
        <button className="tm-button is-main" disabled={waits || query.trim().length < 2}>{waits ? "Ищу…" : "Найти"}</button>
        <button type="button" className="tm-button" onClick={() => pick(false)}><FileSearch size={15} />Файл</button>
        <button type="button" className="tm-button" onClick={() => pick(true)}><FolderSearch size={15} />Папка</button>
      </form>
      <div className="tm-scroll">
        {!found && <p className="tm-empty">Файл не удаляется или не переименовывается? Перетащите его сюда — покажу, какая программа его держит.</p>}
        {found && !found.rows.length && <p className="tm-empty">«{asked}» никто не держит. Процессы администратора и системы видны не все.</p>}
        {found?.cut && <p className="tm-note"><TriangleAlert size={15} />Файлов слишком много, показана часть. Уточните путь</p>}
        {found?.rows.map((h) => (
          <section key={h.id} className="tm-card">
            <header>
              <AppIcon app="" exe={h.path} size={26} />
              <div><b>{h.name}</b><small title={h.path}>Процесс {h.pid}{h.path && ` · ${h.path}`}</small></div>
              {h.vital ? <small>Нужен Windows</small> : <span className="tm-actions">
                <Sure disabled={busy} title="Сначала попросит окно закрыться" go={() => void act({ what: "end", ids: [h.id], force: false })}>Завершить</Sure>
                <Sure disabled={busy} title="Сразу, без сохранения" go={() => void act({ what: "end", ids: [h.id], force: true })}>Силой</Sure>
              </span>}
            </header>
            <ul>{h.files.map((f) => <li key={f}>{f}</li>)}</ul>
          </section>
        ))}
      </div>
    </>
  );
}

export function Disks({ onError }: PageProps) {
  const { list, refresh } = useList(() => call("tm_disks"), onError);
  const all = useMemo(() => [...(list ?? [])].sort((a: DiskInfo, b: DiskInfo) => a.number - b.number), [list]);
  return (
    <>
      <Head title="Диски" refresh={refresh} />
      <div className="tm-scroll">
        {!list && <p className="tm-empty">Спрашиваю диски…</p>}
        {list && !all.length && <p className="tm-empty">Windows не показывает ни одного диска</p>}
        {all.map((d) => (
          <section key={d.number} className="tm-card">
            <header>
              <div><b>{d.name}</b><small>{[d.kind, bytes(d.size), d.celsius !== null && `${d.celsius} °C`].filter(Boolean).join(" · ")}</small></div>
              <span className={d.failing ? "tm-state is-bad" : "tm-state is-on"}>{d.failing && <TriangleAlert size={14} />}{d.state}</span>
            </header>
            {d.rooms.map(([letter, free, size]) => (
              <div key={letter} className="tm-room">
                <b>{letter}</b><i style={{ "--full": `${size ? ((size - free) * 100) / size : 0}%` } as React.CSSProperties} /><small>свободно {bytes(free)} из {bytes(size)}</small>
              </div>
            ))}
            <p>{d.about}</p>
          </section>
        ))}
      </div>
    </>
  );
}
