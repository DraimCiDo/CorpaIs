import { tr } from "../i18n";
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

const PLACE: Record<string, string> = { get mine() { return tr("Только вы", "Current user"); }, get myFolder() { return tr("Только вы, папка", "Current user, folder"); }, get all() { return tr("Все", "All"); }, get all32() { return tr("Все", "All"); }, get allFolder() { return tr("Все, папка", "All users, folder"); } };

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
    { id: "title", title: tr("Программа", "App"), width: "minmax(180px, 1.2fr)", value: (e) => e.title, cell: (e) => <span className="tm-two"><AppIcon app="" exe={e.missing ? "" : e.program} size={22} /><span><b>{e.title}</b>{e.missing ? <small className="is-warning">{tr("Файла уже нет", "File missing")}</small> : <Signed path={e.program} />}</span></span> },
    { id: "command", title: tr("Команда", "Command"), width: "minmax(0, 1.6fr)", value: (e) => e.command, cell: (e) => <small title={e.command}>{e.command}</small> },
    { id: "place", title: tr("Для кого", "Scope"), width: "130px", value: (e) => PLACE[e.place], cell: (e) => PLACE[e.place] },
    { id: "on", title: tr("Включена", "Enabled"), width: "90px", value: (e) => Number(!e.on), cell: (e) => <Toggle label={e.title} on={e.on} disabled={busy} change={(on) => void act({ what: "startup", place: e.place, name: e.name, on })} /> },
  ];
  return (
    <>
      <Head title={tr("Автозагрузка", "Startup apps")} note={list ? tr(`включено ${list.filter((e) => e.on).length} из ${list.length}`, `${list.filter((e) => e.on).length} of ${list.length} enabled`) : undefined} query={query} setQuery={setQuery} refresh={refresh} />
      <Table rows={rows} columns={columns} id={(e) => `${e.place}|${e.name}`} first="title" empty={tr("Вместе с Windows ничего не запускается", "No apps start with Windows")} />
    </>
  );
}

const STATE = { get running() { return tr("Работает", "Running"); }, get stopped() { return tr("Остановлена", "Stopped"); }, get between() { return tr("Меняется", "Changing"); } };
const STARTS = [["automatic", "Сразу", "Automatic"], ["late", "С задержкой", "Delayed"], ["byHand", "По требованию", "Manual"], ["off", "Отключена", "Disabled"]] as const;
const startLabel = (label: string) => {
  const match = STARTS.find((x) => x[1] === label);
  return match ? tr(match[1], match[2]) : label;
};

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
    { id: "title", title: tr("Служба", "Service"), width: "minmax(200px, 1fr)", value: (s) => s.title, cell: (s) => <span className="tm-two"><span><b title={s.title}>{s.title}</b><small>{s.name}{s.pid > 0 && tr(` · процесс ${s.pid}`, ` · process ${s.pid}`)}</small></span></span> },
    { id: "state", title: tr("Состояние", "Status"), width: "110px", value: (s) => STATE[s.state], cell: (s) => <span className={s.state === "running" ? "tm-state is-on" : "tm-state"}>{STATE[s.state]}</span> },
    { id: "start", title: tr("Запуск", "Startup type"), width: "150px", value: (s) => startLabel(s.start), cell: (s) => s.needed || !STARTS.some((x) => x[1] === s.start)
      ? startLabel(s.start)
      : <Select className="tm-select" label={tr(`Запуск: ${s.title}`, `Startup: ${s.title}`)} enabled={!busy} value={STARTS.find((x) => x[1] === s.start)![0]} options={STARTS.map(([id, ru, en]) => [id, tr(ru, en)])} onChange={(start) => void act({ what: "serviceStart", name: s.name, start })} /> },
    { id: "do", title: "", width: "210px", cell: (s) => s.needed ? <small>{tr("Нужна Windows", "Required by Windows")}</small> : (
      <span className="tm-actions">
        {s.state === "stopped"
          ? <button className="tm-button" disabled={busy || s.start === "Отключена"} onClick={() => void act({ what: "service", name: s.name, run: "start" })}>{tr("Запустить", "Start")}</button>
          : <>
            <Sure disabled={busy} go={() => void act({ what: "service", name: s.name, run: "stop" })}>{tr("Остановить", "Stop")}</Sure>
            <Sure disabled={busy} go={() => void act({ what: "service", name: s.name, run: "restart" })}>{tr("Перезапуск", "Restart")}</Sure>
          </>}
      </span>
    ) },
  ];
  return (
    <>
      <Head title={tr("Службы", "Services")} note={list ? tr(`работают ${list.filter((s) => s.state === "running").length} из ${list.length}`, `${list.filter((s) => s.state === "running").length} of ${list.length} running`) : undefined} query={query} setQuery={setQuery} refresh={refresh}>
        <Choice value={show} options={[["all", tr("Все", "All")], ["running", tr("Работают", "Running")], ["stopped", tr("Остановлены", "Stopped")]]} change={setShow} />
      </Head>
      <Table rows={rows} columns={columns} id={(s) => s.name} first="title" empty={tr("Таких служб нет", "No matching services")} />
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
    { id: "name", title: tr("Задание", "Task"), width: "minmax(200px, 1fr)", value: (t) => t.name, cell: (t) => <span className="tm-two">{t.program && <AppIcon app="" exe={t.program} size={22} />}<span><b title={t.path}>{t.name}</b><small title={t.program ?? t.path}>{t.program ?? t.path}</small></span></span> },
    { id: "next", title: tr("Следующий запуск", "Next run"), width: "160px", value: (t) => t.next ?? 0, cell: (t) => (t.runs ? tr("Выполняется", "Running") : wallTime(t.next)) },
    { id: "last", title: tr("Последний", "Last run"), width: "160px", value: (t) => t.last ?? 0, cell: (t) => <span className="tm-two"><span>{wallTime(t.last)}{t.last !== null && t.result !== 0 && !t.runs && <small>{tr("Код ", "Code ")}{`0x${(t.result >>> 0).toString(16).toUpperCase()}`}</small>}</span></span> },
    { id: "on", title: tr("Включено", "Enabled"), width: "90px", value: (t) => Number(!t.on), cell: (t) => <Toggle label={t.name} on={t.on} disabled={busy} change={(on) => void act({ what: "task", path: t.path, on })} /> },
    { id: "do", title: "", width: "110px", cell: (t) => <Sure disabled={busy || !t.on || t.runs} go={() => void act({ what: "runTask", path: t.path })}>{tr("Запустить", "Start")}</Sure> },
  ];
  return (
    <>
      <Head title={tr("Задания", "Scheduled tasks")} note={rows ? String(rows.length) : undefined} query={query} setQuery={setQuery} refresh={refresh}>
        <Choice value={whose} options={[["apps", tr("Программ", "Apps")], ["windows", "Windows"]]} change={setWhose} />
      </Head>
      <Table rows={rows} columns={columns} id={(t) => t.path} first="name" empty={tr("Заданий нет", "No scheduled tasks")} />
    </>
  );
}

const LINK = { get listening() { return tr("Ждёт", "Listening"); }, get connected() { return tr("Соединено", "Connected"); }, get passing() { return tr("Меняется", "Changing"); }, get open() { return tr("Открыт", "Open"); } };

export function Connections({ onError, active }: PageProps & { active: boolean }) {
  const [query, setQuery] = useState("");
  const [show, setShow] = useState<"links" | "ports">("links");
  const [list, setList] = useState<Socket[] | null>(null);
  const refresh = () => call("tm_sockets").then(setList, (e) => onError(String(e)));
  usePoll(refresh, 3000, active);
  const { act, busy } = useAct(onError, refresh);
  const rows = list?.filter((s) => (s.remote !== null) === (show === "links") && has(query, s.name, s.path, s.local, s.remote, String(s.pid))) ?? null;
  const columns: Column<Socket>[] = [
    { id: "name", title: tr("Программа", "App"), width: "minmax(180px, 1fr)", value: (s) => s.name, cell: (s) => <span className="tm-two"><AppIcon app="" exe={s.path} size={18} /><b title={s.path}>{s.name}</b><small>{s.pid}</small></span> },
    { id: "kind", title: tr("Вид", "Type"), width: "60px", value: (s) => (s.tcp ? "TCP" : "UDP"), cell: (s) => (s.tcp ? "TCP" : "UDP") },
    { id: "local", title: tr("Здесь", "Local"), width: "minmax(0, .8fr)", value: (s) => s.local, cell: (s) => <span title={s.local}>{s.local}</span> },
    ...(show === "links" ? [{ id: "remote", title: tr("Там", "Remote"), width: "minmax(0, .8fr)", value: (s: Socket) => s.remote ?? "", cell: (s: Socket) => <span title={s.remote ?? ""}>{s.remote}</span> }] : []),
    { id: "state", title: tr("Состояние", "Status"), width: "110px", value: (s) => LINK[s.state], cell: (s) => LINK[s.state] },
    // Windows умеет рвать только такие.
    ...(show === "links" ? [{ id: "do", title: "", width: "110px", cell: (s: Socket) => s.tcp && s.state === "connected" && !s.local.startsWith("[") && <Sure disabled={busy} go={() => void act({ what: "cut", local: s.local, remote: s.remote! })}>{tr("Разорвать", "Disconnect")}</Sure> }] : []),
  ];
  return (
    <>
      <Head title={tr("Соединения", "Connections")} note={rows ? String(rows.length) : undefined} query={query} setQuery={setQuery} placeholder={tr("Программа, адрес или порт", "App, address or port")}>
        <Choice value={show} options={[["links", tr("Соединения", "Connections")], ["ports", tr("Открытые порты", "Open ports")]]} change={setShow} />
      </Head>
      <Table key={show} rows={rows} columns={columns} id={(s) => `${s.tcp}|${s.local}|${s.remote}|${s.pid}`} first="name" empty={tr("Ничего нет", "Nothing to show")} />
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
      <Head title={tr("Кто держит файл", "File locks")} />
      <form className="tm-ask" onSubmit={(e) => { e.preventDefault(); void look(query); }}>
        <label className="tm-find"><FileSearch size={15} /><input type="search" value={query} placeholder={tr("Путь или часть имени файла", "Path or part of the filename")} aria-label={tr("Путь или часть имени файла", "Path or part of the filename")} onChange={(e) => setQuery(e.target.value)} /></label>
        <button className="tm-button is-main" disabled={waits || query.trim().length < 2}>{waits ? tr("Ищу…", "Searching…") : tr("Найти", "Find")}</button>
        <button type="button" className="tm-button" onClick={() => pick(false)}><FileSearch size={15} />{tr("Файл", "File")}</button>
        <button type="button" className="tm-button" onClick={() => pick(true)}><FolderSearch size={15} />{tr("Папка", "Folder")}</button>
      </form>
      <div className="tm-scroll">
        {!found && <p className="tm-empty">{tr("Файл не удаляется или не переименовывается? Перетащите его сюда — покажу, какая программа его держит.", "Can't delete or rename a file? Drop it here to see which app is using it.")}</p>}
        {found && !found.rows.length && <p className="tm-empty">{tr("«", "“")}{asked}{tr("» никто не держит. Процессы администратора и системы видны не все.", "” is not held by any visible process. Some administrator and system processes may be hidden.")}</p>}
        {found?.cut && <p className="tm-note"><TriangleAlert size={15} />{tr("Файлов слишком много, показана часть. Уточните путь", "Too many files; partial results. Refine the path")}</p>}
        {found?.rows.map((h) => (
          <section key={h.id} className="tm-card">
            <header>
              <AppIcon app="" exe={h.path} size={26} />
              <div><b>{h.name}</b><small title={h.path}>{tr("Процесс ", "Process ")}{h.pid}{h.path && ` · ${h.path}`}</small></div>
              {h.vital ? <small>{tr("Нужен Windows", "Required by Windows")}</small> : <span className="tm-actions">
                <Sure disabled={busy} title={tr("Сначала попросит окно закрыться", "Asks the window to close first")} go={() => void act({ what: "end", ids: [h.id], force: false })}>{tr("Завершить", "End task")}</Sure>
                <Sure disabled={busy} title={tr("Сразу, без сохранения", "Immediately, without saving")} go={() => void act({ what: "end", ids: [h.id], force: true })}>{tr("Силой", "Force end")}</Sure>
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
      <Head title={tr("Диски", "Disks")} refresh={refresh} />
      <div className="tm-scroll">
        {!list && <p className="tm-empty">{tr("Спрашиваю диски…", "Reading disks…")}</p>}
        {list && !all.length && <p className="tm-empty">{tr("Windows не показывает ни одного диска", "Windows does not report any disks")}</p>}
        {all.map((d) => (
          <section key={d.number} className="tm-card">
            <header>
              <div><b>{d.name}</b><small>{[d.kind, bytes(d.size), d.celsius !== null && `${d.celsius} °C`].filter(Boolean).join(" · ")}</small></div>
              <span className={d.failing ? "tm-state is-bad" : "tm-state is-on"}>{d.failing && <TriangleAlert size={14} />}{d.state}</span>
            </header>
            {d.rooms.map(([letter, free, size]) => (
              <div key={letter} className="tm-room">
                <b>{letter}</b><i style={{ "--full": `${size ? ((size - free) * 100) / size : 0}%` } as React.CSSProperties} /><small>{tr("свободно ", "free: ")}{bytes(free)}{tr(" из ", " of ")}{bytes(size)}</small>
              </div>
            ))}
            <p>{d.about}</p>
          </section>
        ))}
      </div>
    </>
  );
}
