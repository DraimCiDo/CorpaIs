import { tr } from "../i18n";
// Процессы: по программам или деревом, со сведениями о выбранном.
import { Fragment, useEffect, useState } from "react";
import { ArrowDown, ArrowUp, ChevronRight, CirclePause, FolderOpen, ShieldAlert, TriangleAlert } from "lucide-react";
import { call } from "../bridge";
import { AppIcon } from "../dock/AppIcon";
import { bytes } from "../format";
import { linux } from "../platform";
import { Choice, Toggle } from "../window/controls";
import { App, Column, Details, LEAK, Priority, Proc, Sort, Threads, View, coresOf, family, groupApps, heat, maskOf, percent, pickApps, rate, sortBy, treeOf } from "./model";
import { Head, PageProps, Sure, useAct } from "./parts";

const COLUMNS = (): [Column, string][] => linux
  ? [["cpu", tr("Процессор", "CPU")], ["memory", tr("Память", "Memory")]]
  : [["cpu", tr("Процессор", "CPU")], ["memory", tr("Память", "Memory")], ["io", tr("Чтение, запись", "Read, write")], ["gpu", tr("Видеокарта", "GPU")]];
const TEXT: Record<Exclude<Column, "name">, (v: number) => string> = {
  cpu: percent, gpu: percent, memory: bytes, io: (v) => (v ? rate(v) : "0"),
};
const PRIORITIES = (): [Priority, string][] => [["idle", tr("Самый низкий", "Low")], ["below", tr("Ниже", "Below normal")], ["normal", tr("Обычный", "Normal")], ["above", tr("Выше", "Above normal")], ["high", tr("Высокий", "High")]];

type Amounts = Pick<Proc, "cpu" | "memory" | "io" | "gpu">;

/** Выбрана программа целиком или один её процесс. */
type Chosen = { app: App; proc: Proc | null };

export function Processes({ view, refresh, onError }: PageProps & { view: View; refresh: () => Promise<void> }) {
  const [mode, setMode] = useState<"apps" | "tree">("apps");
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<Sort>({ by: "cpu", down: true });
  const [open, setOpen] = useState<ReadonlySet<string>>(new Set());
  const [closed, setClosed] = useState<ReadonlySet<string>>(new Set());
  const [chosen, setChosen] = useState("");
  const { totals, apps } = view;
  const most = { cpu: 100, gpu: 100, memory: linux ? Math.max(...apps.map((a) => a.memory), 1) * 4 : totals.memory.total, io: 100 * 1024 * 1024 };
  const flip = (set: ReadonlySet<string>, key: string) => {
    const next = new Set(set);
    if (!next.delete(key)) next.add(key);
    return next;
  };
  const head: Record<Exclude<Column, "name">, string> = {
    cpu: percent(totals.cpu),
    memory: percent((totals.memory.used * 100) / (totals.memory.total || 1)),
    io: rate(totals.read + totals.write),
    gpu: totals.gpu === null ? "" : percent(totals.gpu),
  };
  const cells = (of: Amounts) => COLUMNS().map(([id]) => {
    const key = id as Exclude<Column, "name">;
    return <span key={id} role="cell" className="tm-heat" style={{ "--heat": heat(of[key], most[key]) } as React.CSSProperties}>{TEXT[key](of[key])}</span>;
  });
  const row = (key: string, app: App, proc: Proc | null, depth: number, expand?: { on: boolean; go: () => void; count: number }) => {
    const one = proc ?? app.procs[0];
    const paused = proc ? proc.paused : app.procs.every((p) => p.paused);
    const leak = (proc ? [proc] : app.procs).some((p) => p.leak);
    return (
      <div key={key} role="row" aria-selected={chosen === key} className="tm-row tm-process" tabIndex={0} title={app.path}
        onClick={() => setChosen(key)}
        onDoubleClick={expand?.go}
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === " ") setChosen(key);
          else if (e.key === "ArrowDown") (e.currentTarget.nextElementSibling as HTMLElement | null)?.focus();
          else if (e.key === "ArrowUp") (e.currentTarget.previousElementSibling as HTMLElement | null)?.focus();
          else if (expand && ((e.key === "ArrowRight" && !expand.on) || (e.key === "ArrowLeft" && expand.on))) expand.go();
          else return;
          e.preventDefault();
        }}
      >
        <span role="cell" className="tm-name" style={{ paddingLeft: Math.min(depth, 9) * 12 }}>
          {expand ? (
            <button className="tm-expand" aria-expanded={expand.on} aria-label={expand.on ? tr("Свернуть", "Collapse") : tr("Развернуть", "Expand")} tabIndex={-1} onClick={(e) => { e.stopPropagation(); expand.go(); }} onDoubleClick={(e) => e.stopPropagation()}><ChevronRight size={14} /></button>
          ) : <i className="tm-expand" />}
          <AppIcon app="" exe={app.path} size={18} />
          <b>{app.name}</b>
          <small>{proc || app.procs.length === 1 ? one.pid : app.procs.length}</small>
          {paused && <CirclePause size={14} aria-label={tr("Приостановлен", "Suspended")} />}
          {leak && <TriangleAlert size={14} className="is-warning" aria-label={tr("Похоже на утечку", "Possible leak")} />}
        </span>
        {cells(proc ?? app)}
      </div>
    );
  };

  const all = apps.flatMap((app): [string, Chosen][] => [[app.key, { app, proc: null }], ...app.procs.map((proc): [string, Chosen] => [proc.id, { app, proc }])]);
  const selected = chosen ? new Map(all).get(chosen) : undefined;
  const shown = pickApps(apps, query, sort);
  const tree = mode === "tree" ? treeOf(apps, query, sort, closed) : [];
  return (
    <>
      <Head title={tr("Процессы", "Processes")} note={`${totals.processes}`} query={query} setQuery={setQuery} placeholder={tr("Имя, путь или номер", "Name, path or PID")}>
        {!linux && <Choice value={mode} options={[["apps", tr("Программы", "Apps")], ["tree", tr("Дерево", "Tree")]]} change={setMode} />}
      </Head>
      <div className="tm-split">
        <div className="tm-table" role="table" style={{ "--columns": COLUMNS().length } as React.CSSProperties}>
          <div className="tm-row tm-process is-head" role="row">
            {([["name", tr("Имя", "Name")], ...COLUMNS()] as [Column, string][]).map(([id, title]) => (
              <span key={id} role="columnheader" aria-sort={sort.by === id ? (sort.down ? "descending" : "ascending") : undefined}>
                <button onClick={() => setSort((s) => sortBy(s, id))}>
                  {id !== "name" && <strong>{head[id]}</strong>}
                  <span>{title}{sort.by === id && (sort.down ? <ArrowDown size={12} /> : <ArrowUp size={12} />)}</span>
                </button>
              </span>
            ))}
          </div>
          {mode === "tree"
            ? tree.map((b) => row(b.proc.id, b.app, b.proc, b.depth, b.children ? { on: Boolean(query.trim()) || !closed.has(b.proc.id), count: b.children, go: () => setClosed((c) => flip(c, b.proc.id)) } : undefined))
            : groupApps(shown).map((group) => (
              <Fragment key={group.id}>
                {!linux && <h2>{group.title} <small>{group.apps.length}</small></h2>}
                {group.apps.map((app) => (
                  <Fragment key={app.key}>
                    {row(app.key, app, null, 0, app.procs.length > 1 ? { on: open.has(app.key), count: app.procs.length, go: () => setOpen((o) => flip(o, app.key)) } : undefined)}
                    {open.has(app.key) && app.procs.length > 1 && [...app.procs].sort((a, b) => (sort.by === "name" ? a.pid - b.pid : (b[sort.by] - a[sort.by]) * (sort.down ? 1 : -1)) || a.pid - b.pid).map((p) => row(p.id, app, p, 1))}
                  </Fragment>
                ))}
              </Fragment>
            ))}
          {!(mode === "tree" ? tree : shown).length && <p className="tm-empty">{tr("Ничего не нашлось", "No matches")}</p>}
        </div>
        {selected && <Side key={chosen} {...selected} apps={apps} refresh={refresh} onError={onError} close={() => setChosen("")} />}
      </div>
    </>
  );
}

function Side({ app, proc, apps, refresh, onError, close }: PageProps & Chosen & { apps: App[]; refresh: () => Promise<void>; close: () => void }) {
  const one = proc ?? app.procs[0];
  const single = proc !== null || app.procs.length === 1;
  const [details, setDetails] = useState<Details | null>(null);
  const [threads, setThreads] = useState<Threads | null>(null);
  const [files, setFiles] = useState<string[] | null | undefined>();
  const load = () => (linux ? Promise.resolve() : call("tm_details", { id: one.id }).then(setDetails, () => {}));
  const { act, busy } = useAct(onError, () => Promise.all([refresh(), load()]));
  useEffect(() => {
    void load();
    setThreads(null);
    setFiles(undefined);
  }, [one.id]);
  const ids = (proc ? [proc] : app.procs).map((p) => p.id);
  const paused = (proc ? [proc] : app.procs).every((p) => p.paused);
  const whole = proc ? family(apps, proc.id) : [];
  const end = (what: string[], force: boolean) => {
    if (!linux) return void act({ what: "end", ids: what, force });
    const members = app.procs.filter((p) => what.includes(p.id)).map((p) => ({ pid: p.pid, name: p.id.slice(p.id.indexOf(":") + 1) }));
    call("task_end", { members }).then(refresh).catch((e) => onError(String(e)));
  };
  const cores = details?.cores && { own: coresOf(details.cores[0]), all: coresOf(details.cores[1]) };
  const fail = (e: unknown) => onError(String(e));
  const leak = (proc ? [proc] : app.procs).find((p) => p.leak)?.leak;
  return (
    <aside className="tm-side">
      <header>
        <AppIcon app="" exe={app.path} size={32} />
        <div><b>{app.name}</b><small>{single ? tr(`Процесс ${one.pid}`, `Process ${one.pid}`) : tr(`Процессов: ${app.procs.length}`, `Processes: ${app.procs.length}`)}</small></div>
        <button className="tm-button" aria-label={tr("Закрыть сведения", "Close details")} onClick={close}>×</button>
      </header>
      {leak && <p className="tm-note is-warning"><TriangleAlert size={15} />{LEAK(leak)}</p>}
      {app.vital && <p className="tm-note"><ShieldAlert size={15} />{tr("Без этого Windows не проживёт: завершить нельзя", "Required by Windows; cannot be ended")}</p>}
      <div className="tm-actions">
        <Sure disabled={app.vital || busy} title={tr("Сначала попросит окно закрыться", "Asks the window to close first")} go={() => end(ids, false)}>{tr("Завершить", "End task")}</Sure>
        {!linux && <Sure disabled={app.vital || busy} title={tr("Сразу, без сохранения", "Immediately, without saving")} go={() => end(ids, true)}>{tr("Силой", "Force end")}</Sure>}
        {whole.length > 1 && <Sure disabled={app.vital || busy} title={tr("Вместе со всеми, кого он запустил", "Includes every process it launched")} go={() => end(whole, true)}>{tr("С потомками (", "With children (")}{whole.length})</Sure>}
        {!linux && <button className="tm-button" disabled={app.vital || busy} onClick={() => void act({ what: "pause", ids, on: !paused })}>{paused ? tr("Продолжить", "Continue") : tr("Приостановить", "Suspend")}</button>}
        {app.path && <button className="tm-button" title={tr("Показать в папке", "Show in folder")} aria-label={tr("Показать в папке", "Show in folder")} onClick={() => void call("reveal", { path: app.path }).catch(fail)}><FolderOpen size={15} /></button>}
      </div>
      <dl>
        {app.path && <><dt>{tr("Файл", "File")}</dt><dd>{app.path}</dd></>}
        {details?.signed && <><dt>{tr("Подпись", "Signature")}</dt><dd>{details.signed}</dd></>}
        {details?.user && <><dt>{tr("Пользователь", "User")}</dt><dd>{details.user}</dd></>}
        {!linux && <><dt>{tr("Потоки и дескрипторы", "Threads and handles")}</dt><dd>{one.threads}{tr(" и ", " and ")}{one.handles}</dd></>}
        {single && details?.command && <><dt>{tr("Команда", "Command")}</dt><dd>{details.command}</dd></>}
      </dl>
      {single && details?.priority && !app.vital && (
        <>
          <h3>{tr("Приоритет", "Priority")}</h3>
          <div className="tm-chips">
            {PRIORITIES().map(([id, name]) => <button key={id} aria-pressed={details.priority === id} disabled={busy} onClick={() => void act({ what: "priority", id: one.id, priority: id })}>{name}</button>)}
          </div>
          <label className="tm-switch"><span>{tr("Экономичный режим", "Efficiency mode")}<small>{tr("Работает медленнее и бережёт заряд", "Runs slower and saves power")}</small></span><Toggle label={tr("Экономичный режим", "Efficiency mode")} on={details.efficient} disabled={busy} change={(on) => void act({ what: "efficient", id: one.id, on })} /></label>
        </>
      )}
      {single && cores && !app.vital && (
        <>
          <h3>{tr("Ядра ", "Cores ")}<small>{cores.own.length}{tr(" из ", " of ")}{cores.all.length}</small></h3>
          <div className="tm-chips is-cores">
            {cores.all.map((i) => {
              const on = cores.own.includes(i);
              const next = on ? cores.own.filter((c) => c !== i) : [...cores.own, i];
              return <button key={i} aria-pressed={on} disabled={busy || !next.length} onClick={() => void act({ what: "cores", id: one.id, cores: maskOf(next) })}>{i}</button>;
            })}
          </div>
        </>
      )}
      {single && !linux && (
        <div className="tm-actions">
          <button className="tm-button" onClick={() => void call("tm_files", { id: one.id }).then(setFiles, fail)}>{tr("Открытые файлы", "Open files")}</button>
          <button className="tm-button" onClick={() => void call("tm_threads", { id: one.id }).then(setThreads, fail)}>{tr("Потоки и библиотеки", "Threads and modules")}</button>
        </div>
      )}
      {files === null && <p className="tm-empty">{tr("Windows не даёт заглянуть в этот процесс", "Windows does not allow inspecting this process")}</p>}
      {files && <><h3>{tr("Открытые файлы ", "Open files ")}<small>{files.length}</small></h3><ul>{files.map((f) => <li key={f}>{f}</li>)}</ul></>}
      {threads && (
        <>
          <h3>{tr("Потоки ", "Threads ")}<small>{threads.threads.length}</small></h3>
          <ul>{threads.threads.map((t) => <li key={t.id}>{t.id} · {t.state} · {tr((t.cpu / 1000).toFixed(1).replace(".", ","), (t.cpu / 1000).toFixed(1))}{tr(" с", " s")}{t.from && ` · ${t.from}`}</li>)}</ul>
          {threads.modules && <><h3>{tr("Библиотеки ", "Modules ")}<small>{threads.modules.length}</small></h3><ul>{threads.modules.map((m) => <li key={m}>{m}</li>)}</ul></>}
        </>
      )}
    </aside>
  );
}
