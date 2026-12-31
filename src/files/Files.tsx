// Окно «Файлы»: вкладки, одна или две панели, предпросмотр и дела над файлами.
import { KeyboardEvent, MouseEvent, useCallback, useEffect, useRef, useState } from "react";
import { Archive, ClipboardPaste, Columns2, Copy, Download, Eye, FileText, Film, FolderPlus, House, Image, LayoutGrid, List, Monitor, Music, PanelRight, Pencil, Plus, Redo2, Scissors, Trash2, Undo2, UserRound, X } from "lucide-react";
import { call, onFileDrag, subscribe } from "../bridge";
import { isDraggingOut } from "../drag";
import { bytes } from "../format";
import { useSettings } from "../settings";
import { Choice, Dialog, Menu, NamesDialog, PackDialog, Password } from "./dialogs";
import { Act, Entry, HOME, Job, Outcome, Pane as PaneState, Places, Tab, Tabs, folderOf, freeName, go, nameOf, newId, newPane, newTab, parentOf, restored, same, saved, step } from "./model";
import { PLACE_ICONS, Pane, Shown, View } from "./Pane";
import { Preview } from "./Preview";
import "../taskmgr/taskmgr.css";
import "./files.css";

const ICONS = { home: UserRound, desktop: Monitor, downloads: Download, documents: FileText, pictures: Image, videos: Film, music: Music };
const TABS = "files-tabs";
const VIEW = "files-view";
type Look = View & { peek: boolean };
type Popup =
  | { kind: "ask"; text: string; act: Act }
  | { kind: "password"; text: string; act: Extract<Act, { what: "unpack" }> }
  | { kind: "pack"; files: string[]; dir: string; stem: string }
  | { kind: "names"; entries: Entry[]; taken: string[] };

const look = (): Look => {
  try {
    return { tiles: false, hidden: false, peek: true, ...JSON.parse(localStorage.getItem(VIEW) ?? "{}") };
  } catch {
    return { tiles: false, hidden: false, peek: true };
  }
};
const ARCHIVE = /\.(zip|7z|rar|tar|gz|tgz|bz2|xz|zst|cab|iso)$/i;

export function Files() {
  useSettings();
  const [places, setPlaces] = useState<Places | null>(null);
  const [tabs, setTabs] = useState<Tabs | null>(null);
  const [view, setView] = useState(look);
  const [shown, setShown] = useState<Record<number, Shown>>({});
  const [undo, setUndo] = useState<Pick<Outcome, "undo" | "redo">>({ undo: null, redo: null });
  const [jobs, setJobs] = useState<Job[]>([]);
  const [popup, setPopup] = useState<Popup | null>(null);
  const [menu, setMenu] = useState<{ x: number; y: number; items: Choice[] } | null>(null);
  const [cut, setCut] = useState<ReadonlySet<string>>(new Set());
  const [naming, setNaming] = useState<string | null>(null);
  const [made, setMade] = useState<string[]>([]);
  const [tick, setTick] = useState(0);
  const [error, setError] = useState("");
  const [over, setOver] = useState<string | null>(null);

  const loadPlaces = () => call("fx_places").then((p) => {
    setPlaces(p);
    return p;
  });
  useEffect(() => {
    loadPlaces().then((p) => setTabs(restored(localStorage.getItem(TABS), p.first)), (e) => setError(String(e)));
    const stops = [
      subscribe<string>("fx-open", (folder) => openTab(folder)),
      subscribe<Job>("fx-job", (job) => setJobs((all) => job.part === null ? all.filter((j) => j.id !== job.id) : all.some((j) => j.id === job.id) ? all.map((j) => (j.id === job.id ? job : j)) : [...all, job])),
    ];
    return () => stops.forEach((stop) => stop());
  }, []);
  useEffect(() => void (tabs && localStorage.setItem(TABS, saved(tabs))), [tabs]);
  useEffect(() => localStorage.setItem(VIEW, JSON.stringify(view)), [view]);
  useEffect(() => {
    if (!error) return;
    const timer = setTimeout(() => setError(""), 8000);
    return () => clearTimeout(timer);
  }, [error]);

  const tab = tabs?.list.find((t) => t.id === tabs.open);
  const pane = tab?.panes[tab.side];
  const here = pane ? shown[pane.id] : undefined;
  const chosen = here?.chosen ?? [];
  const folder = pane ? folderOf(pane) : HOME;
  /** Куда класть новое. В начале и среди найденного класть некуда. */
  const into = folder !== HOME && !here?.everywhere ? folder : null;

  const changeTab = (id: number, change: (tab: Tab) => Tab) => setTabs((t) => t && { ...t, list: t.list.map((x) => (x.id === id ? change(x) : x)) });
  const changePane = (id: number, change: (pane: PaneState) => PaneState) => setTabs((t) => t && { ...t, list: t.list.map((x) => ({ ...x, panes: x.panes.map((p) => (p.id === id ? change(p) : p)) })) });
  const openTab = (at: string) => setTabs((t) => {
    const fresh = newTab(at);
    return { list: [...(t?.list ?? []), fresh], open: fresh.id };
  });
  const closeTab = (id: number) => setTabs((t) => {
    if (!t) return t;
    const at = t.list.findIndex((x) => x.id === id);
    const list = t.list.filter((x) => x.id !== id);
    if (!list.length) list.push(newTab(HOME));
    return { list, open: t.open === id ? list[Math.min(at, list.length - 1)].id : t.open };
  });
  const split = () => tab && changeTab(tab.id, (t) => (t.panes.length > 1 ? { ...t, panes: [t.panes[t.side]], side: 0 } : { ...t, panes: [...t.panes, newPane(folder)], side: 1 }));
  const goTo = (at: string) => pane && changePane(pane.id, (p) => go(p, at));

  const act = useCallback(async (what: Act, sure = false): Promise<Outcome | null> => {
    try {
      const done = await call("fx_act", { id: newId(), act: what, sure });
      setUndo({ undo: done.undo, redo: done.redo });
      if (done.ask) setPopup({ kind: "ask", text: done.ask, act: what });
      else if (done.locked && what.what === "unpack") setPopup({ kind: "password", text: done.trouble ?? "", act: what });
      else {
        if (done.trouble) setError(done.trouble);
        setMade(done.made);
        setTick((n) => n + 1);
        void loadPlaces();
      }
      return done;
    } catch (e) {
      setError(String(e));
      setTick((n) => n + 1);
      return null;
    }
  }, []);

  const open = (entry: Entry) => {
    // Папка из правой панели открывается в ней же: щелчок её уже выбрал.
    if (entry.dir) return goTo(entry.path);
    call("open_target", { target: entry.path, admin: false }).catch((e) => setError(`${entry.name}: ${e}`));
  };
  const copy = (move: boolean) => {
    if (!chosen.length) return;
    const paths = chosen.map((e) => e.path);
    call("fx_copy", { paths, cut: move }).then(() => setCut(new Set(move ? paths : [])), (e) => setError(String(e)));
  };
  const paste = async () => {
    if (!into) return;
    try {
      const held = await call("fx_held");
      if (!held.paths.length) return setError("В буфере обмена нет файлов");
      const done = await act({ what: held.cut ? "move" : "copy", files: held.paths, to: into });
      if (held.cut && done) {
        setCut(new Set());
        await call("fx_forget");
      }
    } catch (e) {
      setError(String(e));
    }
  };
  const create = async (what: "folder" | "file") => {
    if (!into || !here) return;
    const name = what === "folder" ? freeName(here.all.map((e) => e.name), "Новая папка") : freeName(here.all.map((e) => e.name), "Новый файл", ".txt");
    const done = await act({ what, dir: into, name });
    if (done?.made[0]) setNaming(done.made[0]);
  };
  const rename = () => {
    if (chosen.length === 1) setNaming(chosen[0].path);
    else if (chosen.length > 1) {
      const paths = new Set(chosen.map((e) => e.path));
      setPopup({ kind: "names", entries: chosen, taken: (here?.all ?? []).filter((e) => !paths.has(e.path)).map((e) => e.name) });
    }
  };
  const remove = (forGood: boolean) => chosen.length > 0 && void act({ what: forGood ? "erase" : "remove", files: chosen.map((e) => e.path) });
  const pack = () => {
    if (!chosen.length) return;
    const dir = into ?? parentOf(chosen[0].path);
    const stem = chosen.length === 1 ? chosen[0].name.replace(chosen[0].dir ? /$^/ : /\.[^.]+$/, "") : nameOf(dir).replace(":", "");
    setPopup({ kind: "pack", files: chosen.map((e) => e.path), dir, stem });
  };
  const unpack = (entry: Entry) => void act({ what: "unpack", archive: entry.path, dir: parentOf(entry.path), password: null });
  const shell = (verb: "properties" | "openas", path: string) => call("fx_shell", { path, verb }).catch((e) => setError(String(e)));
  const other = tab && tab.panes.length > 1 ? folderOf(tab.panes[1 - tab.side]) : null;

  const showMenu = (e: MouseEvent, entry: Entry | null) => {
    e.preventDefault();
    const files = entry && !chosen.some((c) => c.path === entry.path) ? [entry] : chosen;
    const paths = files.map((f) => f.path);
    const items: Choice[] = entry ? [
      { name: "Открыть", keys: "Enter", go: () => open(entry) },
      ...(entry.dir ? [{ name: "Открыть в новой вкладке", go: () => openTab(entry.path) }] : [{ name: "Открыть с помощью…", off: files.length > 1, go: () => void shell("openas", entry.path) }]),
      ...(files.length === 1 && ARCHIVE.test(entry.name) ? [{ name: "Распаковать сюда", go: () => unpack(entry) }] : []),
      { name: "Упаковать в архив…", go: pack },
      null,
      { name: "Вырезать", keys: "Ctrl+X", go: () => copy(true) },
      { name: "Копировать", keys: "Ctrl+C", go: () => copy(false) },
      ...(other && !same(other, folder) ? [
        { name: "Скопировать в другую панель", go: () => void act({ what: "copy", files: paths, to: other }) },
        { name: "Перенести в другую панель", go: () => void act({ what: "move", files: paths, to: other }) },
      ] : []),
      { name: files.length > 1 ? "Копировать пути" : "Копировать путь", go: () => void call("copy_text", { text: paths.join("\r\n") }).catch((x) => setError(String(x))) },
      null,
      { name: files.length > 1 ? "Переименовать все…" : "Переименовать", keys: "F2", go: rename },
      { name: "Удалить", keys: "Del", danger: true, go: () => remove(false) },
      null,
      ...(here?.everywhere ? [{ name: "Перейти к файлу", go: () => { goTo(parentOf(entry.path)); setMade([entry.path]); } }] : []),
      { name: "Показать в Проводнике", go: () => void call("reveal", { path: entry.path }).catch((x) => setError(String(x))) },
      { name: "Свойства", go: () => void shell("properties", entry.path) },
    ] : [
      { name: "Новая папка", keys: "Ctrl+Shift+N", go: () => void create("folder") },
      { name: "Новый текстовый файл", go: () => void create("file") },
      null,
      { name: "Вставить", keys: "Ctrl+V", go: () => void paste() },
      { name: "Отменить", keys: "Ctrl+Z", off: !undo.undo, go: () => void act({ what: "undo" }) },
      null,
      { name: view.hidden ? "Не показывать скрытые" : "Показывать скрытые", go: () => setView({ ...view, hidden: !view.hidden }) },
      { name: "Свойства папки", go: () => void shell("properties", folder) },
    ];
    setMenu({ x: e.clientX, y: e.clientY, items });
  };

  // Брошенное сюда: из другой программы, из другой панели или из этой же.
  const drop = useRef<(x: number, y: number, paths: string[]) => void>(() => {});
  drop.current = (x, y, paths) => {
    const to = document.elementFromPoint(x, y)?.closest<HTMLElement>("[data-drop]")?.dataset.drop;
    if (!to) return;
    const files = paths.filter((p) => !same(p, to));
    const moved = files.filter((p) => !same(parentOf(p), to));
    // Взяли и отпустили на том же месте.
    if (!files.length || (isDraggingOut() && !moved.length)) return;
    setMenu({
      x, y, items: [
        ...(moved.length ? [{ name: `Перенести в «${nameOf(to)}»`, go: () => void act({ what: "move", files: moved, to }) }] : []),
        { name: `Скопировать в «${nameOf(to)}»`, go: () => void act({ what: "copy", files, to }) },
        null,
        { name: "Отмена", go: () => {} },
      ],
    });
  };
  useEffect(() => {
    let timer = 0;
    const stop = onFileDrag((event) => {
      clearTimeout(timer);
      if (event.type === "drop") {
        setOver(null);
        return drop.current(event.x, event.y, event.paths);
      }
      setOver(document.elementFromPoint(event.x, event.y)?.closest<HTMLElement>("[data-drop]")?.dataset.drop ?? null);
      timer = window.setTimeout(() => setOver(null), 400);
    });
    return () => {
      clearTimeout(timer);
      stop();
    };
  }, []);

  const keys = (e: KeyboardEvent) => {
    if (popup || menu || !pane || !tabs) return;
    const cycle = (by: number) => {
      const at = tabs.list.findIndex((t) => t.id === tabs.open);
      setTabs({ ...tabs, open: tabs.list[(at + by + tabs.list.length) % tabs.list.length].id });
    };
    // По месту клавиши, а не по букве: раскладка может быть русской.
    const combo = `${e.ctrlKey ? "Ctrl+" : ""}${e.shiftKey ? "Shift+" : ""}${e.altKey ? "Alt+" : ""}${e.code}`;
    const map: Record<string, () => unknown> = {
      "Ctrl+KeyC": () => copy(false), "Ctrl+KeyX": () => copy(true), "Ctrl+KeyV": paste,
      "Ctrl+KeyZ": () => act({ what: "undo" }), "Ctrl+KeyY": () => act({ what: "redo" }), "Ctrl+Shift+KeyZ": () => act({ what: "redo" }),
      "Ctrl+KeyT": () => openTab(folder), "Ctrl+KeyW": () => closeTab(tabs.open), "Ctrl+Tab": () => cycle(1), "Ctrl+Shift+Tab": () => cycle(-1),
      "Ctrl+Shift+KeyN": () => create("folder"), "Ctrl+KeyF": () => document.querySelector<HTMLInputElement>(".fx-pane.is-active [data-find]")?.focus(),
      "Ctrl+KeyH": () => setView({ ...view, hidden: !view.hidden }),
      F2: rename, Delete: () => remove(false), "Shift+Delete": () => remove(true), F5: () => setTick((n) => n + 1), F6: split,
      Backspace: () => changePane(pane.id, (p) => step(p, -1)), "Alt+ArrowLeft": () => changePane(pane.id, (p) => step(p, -1)), "Alt+ArrowRight": () => changePane(pane.id, (p) => step(p, 1)),
      "Alt+ArrowUp": () => goTo(parentOf(folder)), "Alt+Enter": () => chosen[0] && shell("properties", chosen[0].path),
    };
    const run = map[combo];
    if (!run) return;
    e.preventDefault();
    // Удержанная клавиша не удаляет и не отменяет дальше.
    if (!e.repeat) void run();
  };

  const tool = (title: string, icon: React.ReactNode, run: () => unknown, off = false, on?: boolean) => (
    <button title={title} aria-label={title} disabled={off} aria-pressed={on} onClick={() => void run()}>{icon}</button>
  );
  return (
    <div className="tm fx" onKeyDown={keys} onContextMenu={(e) => !(e.target instanceof HTMLInputElement) && e.preventDefault()} data-over={over ?? undefined}>
      <nav aria-label="Места">
        <button aria-current={folder === HOME ? "page" : undefined} onClick={() => goTo(HOME)}><House size={16} />Начало</button>
        {places?.folders.map((p) => {
          const Icon = ICONS[p.kind];
          return <button key={p.path} data-drop={p.path} title={p.path} className={over === p.path ? "is-over" : undefined} aria-current={same(folder, p.path) ? "page" : undefined} onClick={() => goTo(p.path)} onAuxClick={(e) => e.button === 1 && openTab(p.path)}><Icon size={16} />{p.name}</button>;
        })}
        <hr />
        {places?.drives.map((d) => {
          const Icon = PLACE_ICONS[d.kind];
          return (
            <button key={d.path} data-drop={d.path} title={d.name} className={over === d.path ? "is-over" : undefined} aria-current={same(folder, d.path) ? "page" : undefined} onClick={() => goTo(d.path)} onAuxClick={(e) => e.button === 1 && openTab(d.path)}>
              <Icon size={16} />{d.path.slice(0, 2)}{d.total > 0 && <small>{bytes(d.free)}</small>}
            </button>
          );
        })}
      </nav>
      <main>
        {error && <p className="tm-error" role="alert">{error}</p>}
        <div className="fx-tabs" role="tablist">
          {tabs?.list.map((t) => {
            const name = t.panes.map((p) => (folderOf(p) === HOME ? "Начало" : nameOf(folderOf(p)))).join(" | ");
            return (
              <div key={t.id} role="tab" tabIndex={-1} aria-selected={t.id === tabs.open} title={name} onPointerDown={(e) => e.button === 0 && setTabs({ ...tabs, open: t.id })} onAuxClick={(e) => e.button === 1 && closeTab(t.id)}>
                <span>{name}</span>
                <button aria-label={`Закрыть вкладку «${name}»`} onPointerDown={(e) => e.stopPropagation()} onClick={() => closeTab(t.id)}><X size={12} /></button>
              </div>
            );
          })}
          <button title="Новая вкладка (Ctrl+T)" aria-label="Новая вкладка" onClick={() => openTab(folder)}><Plus size={15} /></button>
        </div>
        <div className="fx-tools">
          {tool("Новая папка (Ctrl+Shift+N)", <FolderPlus size={16} />, () => create("folder"), !into)}
          <hr />
          {tool("Вырезать (Ctrl+X)", <Scissors size={16} />, () => copy(true), !chosen.length)}
          {tool("Копировать (Ctrl+C)", <Copy size={16} />, () => copy(false), !chosen.length)}
          {tool("Вставить (Ctrl+V)", <ClipboardPaste size={16} />, paste, !into)}
          {tool("Переименовать (F2)", <Pencil size={16} />, rename, !chosen.length)}
          {tool("Удалить (Del)", <Trash2 size={16} />, () => remove(false), !chosen.length)}
          {tool("Упаковать в архив", <Archive size={16} />, pack, !chosen.length)}
          <hr />
          {tool(undo.undo ? `Отменить: ${undo.undo}` : "Отменять нечего", <Undo2 size={16} />, () => act({ what: "undo" }), !undo.undo)}
          {tool(undo.redo ? `Вернуть: ${undo.redo}` : "Возвращать нечего", <Redo2 size={16} />, () => act({ what: "redo" }), !undo.redo)}
          <span className="spacer" />
          {tool("Скрытые файлы (Ctrl+H)", <Eye size={16} />, () => setView({ ...view, hidden: !view.hidden }), false, view.hidden)}
          {tool(view.tiles ? "Списком" : "Плитками", view.tiles ? <List size={16} /> : <LayoutGrid size={16} />, () => setView({ ...view, tiles: !view.tiles }))}
          {tool("Две панели (F6)", <Columns2 size={16} />, split, false, (tab?.panes.length ?? 1) > 1)}
          {tool("Предпросмотр", <PanelRight size={16} />, () => setView({ ...view, peek: !view.peek }), false, view.peek)}
        </div>
        <div className="fx-panes">
          {tab?.panes.map((p, side) => (
            <Pane
              key={p.id} pane={p} active={side === tab.side} places={places} view={view} cut={cut} tick={tick} made={made} naming={side === tab.side ? naming : null} setNaming={setNaming}
              rename={(entry, name) => void act({ what: "rename", names: [[entry.path, name]] })}
              onGo={(at) => changePane(p.id, (x) => go(x, at))} onStep={(by) => changePane(p.id, (x) => step(x, by))} onOpen={open} onNewTab={openTab}
              onActive={() => side !== tab.side && changeTab(tab.id, (t) => ({ ...t, side }))}
              onShown={(id, now) => setShown((all) => ({ ...all, [id]: now }))} onMenu={showMenu} onError={setError}
            />
          ))}
          {view.peek && folder !== HOME && <Preview entries={chosen} unpack={unpack} />}
        </div>
        <footer className="fx-foot">
          <span>{folder !== HOME || here?.everywhere ? `Объектов: ${here?.list.length.toLocaleString("ru") ?? 0}` : ""}{chosen.length > 0 && ` · выбрано ${chosen.length}${chosen.some((e) => !e.dir) ? `, ${bytes(chosen.reduce((sum, e) => sum + e.size, 0))}` : ""}`}</span>
          {jobs.map((j) => (
            <span key={j.id} className="fx-job">
              {j.title}
              {j.part !== null && j.part > 0 && <progress value={j.part} />}
              <button aria-label="Остановить" title="Остановить" onClick={() => void call("fx_stop", { id: j.id })}><X size={13} /></button>
            </span>
          ))}
        </footer>
      </main>
      {popup?.kind === "ask" && <Dialog title="Удаление" action="Удалить насовсем" danger close={() => setPopup(null)} go={() => { setPopup(null); void act(popup.act, true); }}><p>{popup.text}</p></Dialog>}
      {popup?.kind === "password" && <Password key={popup.text} why={popup.text} close={() => setPopup(null)} go={(password) => { setPopup(null); void act({ ...popup.act, password }); }} />}
      {popup?.kind === "pack" && <PackDialog {...popup} close={() => setPopup(null)} go={(what) => { setPopup(null); void act(what); }} />}
      {popup?.kind === "names" && <NamesDialog {...popup} close={() => setPopup(null)} go={(names) => { setPopup(null); void act({ what: "rename", names }); }} />}
      {menu && <Menu {...menu} close={() => setMenu(null)} />}
    </div>
  );
}
