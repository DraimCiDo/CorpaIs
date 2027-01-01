import { tr, language } from "../i18n";
// Окно «Файлы»: вкладки, одна или две панели, предпросмотр и дела над файлами.
import { KeyboardEvent, MouseEvent, useCallback, useEffect, useRef, useState } from "react";
import { Archive, ArrowLeftRight, ClipboardPaste, Columns2, Copy, CopyCheck, Download, Eye, FileText, Film, FolderPlus, FolderSync, Globe, House, Image, LayoutGrid, List, Monitor, Music, PanelRight, Pencil, PieChart, Plus, Redo2, RefreshCw, Scissors, Server as ServerIcon, Smartphone, Trash2, Undo2, UserRound, X } from "lucide-react";
import { call, onFileDrag, subscribe } from "../bridge";
import { isDraggingOut } from "../drag";
import { bytes } from "../format";
import { PhonePanel } from "../PhonePanel";
import { useSettings } from "../settings";
import { useGlassWindow } from "../glass";
import { addToShelf } from "../stores";
import { Couple } from "./Couple";
import { Choice, Dialog, Menu, NamesDialog, PackDialog, Password } from "./dialogs";
import { Act, Answer, Entry, Far, HOME, Job, Need, Outcome, Pane as PaneState, Places, Server, TAGS, Tab, Tabs, folderOf, freeName, go, isFar, join, nameOf, newId, newPane, newTab, parentOf, restored, same, saved, step, tagOf, tagged, titleOf } from "./model";
import { PLACE_ICONS, Pane, Shown, View } from "./Pane";
import { Preview } from "./Preview";
import { NewKey, ServerDialog, SignIn } from "./servers";
import { Space } from "./Space";
import { Transfers } from "./Transfers";
import { Twins } from "./Twins";
import "../taskmgr/taskmgr.css";
import "./files.css";

const ICONS = { home: UserRound, desktop: Monitor, downloads: Download, documents: FileText, pictures: Image, videos: Film, music: Music };
const TABS = "files-tabs";
const VIEW = "files-view";
type Look = View & { peek: boolean };
type Tool = { kind: "away" } | { kind: "map" | "same"; folder: string } | { kind: "pair"; left: string; right: string };
const TOOLS = { get map() { return tr("Карта места", "Disk space map"); }, get same() { return tr("Одинаковые файлы", "Duplicate files"); }, get pair() { return tr("Сравнение папок", "Compare folders"); }, get away() { return tr("Передача через интернет", "Internet transfer"); } };
type Popup =
  | { kind: "ask"; text: string; act: Act }
  | { kind: "askFar"; text: string; far: Far }
  | { kind: "need"; address: string; need: Need }
  | { kind: "server" }
  | { kind: "password"; text: string; act: Extract<Act, { what: "unpack" }> }
  | { kind: "pack"; files: string[]; dir: string; stem: string }
  | { kind: "phone"; count: number }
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
  useGlassWindow(useSettings().settings);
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
  const [tool, setTool] = useState<Tool | null>(null);
  /** Удалённое отсюда: карта и повторы убирают его у себя, а не читают диск заново. */
  const [gone, setGone] = useState<ReadonlySet<string>>(new Set());
  const [again, setAgain] = useState(0);
  const [marks, setMarks] = useState<string[]>([]);
  const [servers, setServers] = useState<Server[]>([]);
  const [ways, setWays] = useState(0);
  /** Скопированное с сервера живёт, пока в буфер обмена не положили что-то новее. */
  const farHeld = useRef<{ from: string; names: [string, boolean][]; number: number } | null>(null);

  const loadPlaces = () => call("fx_places").then((p) => {
    setPlaces(p);
    return p;
  });
  const loadMarks = () => call("fx_tags").then(setMarks, () => {});
  const loadServers = () => call("fx_servers").then(setServers, () => {});
  const loadWays = () => call("fx_away").then((t) => setWays(t.ways.length + t.rest.length), () => {});
  useEffect(() => {
    void loadMarks();
    void loadServers();
    void loadWays();
    loadPlaces().then((p) => setTabs(restored(localStorage.getItem(TABS), p.first)), (e) => setError(String(e)));
    const stops = [
      subscribe<string>("fx-open", (folder) => openTab(folder)),
      subscribe("fx-away", () => void loadWays()),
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
  /** То же, но только на этом компьютере. */
  const near = into && !isFar(into) ? into : null;
  /** Что подсветить слева. */
  const at = tool?.kind === "away" ? "" : folder;
  const farChosen = chosen.length > 0 && isFar(chosen[0].path);

  const changeTab = (id: number, change: (tab: Tab) => Tab) => setTabs((t) => t && { ...t, list: t.list.map((x) => (x.id === id ? change(x) : x)) });
  const changePane = (id: number, change: (pane: PaneState) => PaneState) => setTabs((t) => t && { ...t, list: t.list.map((x) => ({ ...x, panes: x.panes.map((p) => (p.id === id ? change(p) : p)) })) });
  const openTab = (at: string) => {
    setTool(null);
    setTabs((t) => {
      const fresh = newTab(at);
      return { list: [...(t?.list ?? []), fresh], open: fresh.id };
    });
  };
  const closeTab = (id: number) => setTabs((t) => {
    if (!t) return t;
    const at = t.list.findIndex((x) => x.id === id);
    const list = t.list.filter((x) => x.id !== id);
    if (!list.length) list.push(newTab(HOME));
    return { list, open: t.open === id ? list[Math.min(at, list.length - 1)].id : t.open };
  });
  const split = () => tab && changeTab(tab.id, (t) => (t.panes.length > 1 ? { ...t, panes: [t.panes[t.side]], side: 0 } : { ...t, panes: [...t.panes, newPane(folder)], side: 1 }));
  const goTo = (at: string) => {
    setTool(null);
    if (pane) changePane(pane.id, (p) => go(p, at));
  };
  const show = (path: string) => {
    goTo(parentOf(path));
    setMade([path]);
  };
  const use = (next: Tool) => {
    setGone(new Set());
    setTool(next);
  };

  const act = useCallback(async (what: Act, sure = false): Promise<Outcome | null> => {
    try {
      const done = await call("fx_act", { id: newId(), act: what, sure });
      setUndo({ undo: done.undo, redo: done.redo });
      if (done.ask) setPopup({ kind: "ask", text: done.ask, act: what });
      else if (done.locked && what.what === "unpack") setPopup({ kind: "password", text: done.trouble ?? "", act: what });
      else {
        if (done.trouble) setError(done.trouble);
        else if (what.what === "remove" || what.what === "erase" || what.what === "twins") setGone((all) => new Set([...all, ...what.files]));
        else if (what.what === "undo") setGone(new Set());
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

  /** Дела на сервере: без отмены, зато с вопросом перед удалением. */
  const far = useCallback(async (what: Far, sure = false): Promise<Answer | null> => {
    const looks = what.what === "fetch" && what.look;
    try {
      const done = await call("fx_far", { id: newId(), far: what, sure });
      if (done.ask) setPopup({ kind: "askFar", text: done.ask, far: what });
      else if (done.need) setPopup({ kind: "need", address: "from" in what && what.what === "fetch" ? what.from : what.what === "put" ? what.to : (what as { at: string }).at, need: done.need });
      else if (!looks) {
        setMade(what.what === "folder" ? [join(what.at, what.name)] : what.what === "rename" ? [join(what.at, what.to)] : done.made);
        setTick((n) => n + 1);
      }
      return done;
    } catch (e) {
      setError(String(e));
      if (!looks) setTick((n) => n + 1);
      return null;
    }
  }, []);
  const farNames = (files: Entry[]) => files.map((e): [string, boolean] => [e.name, e.dir]);

  const open = (entry: Entry) => {
    // Папка из правой панели открывается в ней же: щелчок её уже выбрал.
    if (entry.dir) return goTo(entry.path);
    if (isFar(entry.path)) {
      void far({ what: "fetch", from: parentOf(entry.path), names: farNames([entry]), to: "", look: true })
        .then((done) => { if (done?.made[0]) call("open_target", { target: done.made[0], admin: false }).catch((e) => setError(`${entry.name}: ${e}`)); });
      return;
    }
    call("open_target", { target: entry.path, admin: false }).catch((e) => setError(`${entry.name}: ${e}`));
  };
  const copy = (move: boolean) => {
    if (!chosen.length) return;
    const paths = chosen.map((e) => e.path);
    if (farChosen) {
      if (move) return setError(tr("С сервера файлы можно только скопировать", "Files from a server can only be copied"));
      const names = farNames(chosen);
      call("fx_held").then((held) => void (farHeld.current = { from: folder, names, number: held.number }), (e) => setError(String(e)));
      return;
    }
    call("fx_copy", { paths, cut: move }).then(() => setCut(new Set(move ? paths : [])), (e) => setError(String(e)));
  };
  const paste = async () => {
    if (!into) return;
    try {
      const held = await call("fx_held");
      const kept = farHeld.current;
      if (kept && kept.number === held.number) {
        if (isFar(into)) return setError(tr("С сервера на сервер напрямую не скопировать: сначала на этот компьютер", "Cannot copy between servers directly: download to this computer first"));
        await far({ what: "fetch", from: kept.from, names: kept.names, to: into, look: false });
        return;
      }
      if (!held.paths.length) return setError(tr("В буфере обмена нет файлов", "No files on the clipboard"));
      // Вырезанное остаётся на месте: на сервер файлы только копируются.
      if (isFar(into)) return void (await far({ what: "put", files: held.paths, to: into }));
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
    const name = what === "folder" ? freeName(here.all.map((e) => e.name), tr("Новая папка", "New folder")) : freeName(here.all.map((e) => e.name), tr("Новый файл", "New file"), ".txt");
    if (isFar(into)) {
      const made = what === "folder" ? await far({ what: "folder", at: into, name }) : null;
      if (made && !made.need) setNaming(join(into, name));
      return;
    }
    const done = await act({ what, dir: into, name });
    if (done?.made[0]) setNaming(done.made[0]);
  };
  const rename = () => {
    if (chosen.length === 1) setNaming(chosen[0].path);
    else if (chosen.length > 1 && !farChosen) {
      const paths = new Set(chosen.map((e) => e.path));
      setPopup({ kind: "names", entries: chosen, taken: (here?.all ?? []).filter((e) => !paths.has(e.path)).map((e) => e.name) });
    }
  };
  const remove = (forGood: boolean) => chosen.length > 0 && void (farChosen ? far({ what: "erase", at: folder, names: farNames(chosen) }) : act({ what: forGood ? "erase" : "remove", files: chosen.map((e) => e.path) }));
  const pack = () => {
    if (!chosen.length || farChosen) return;
    const dir = into ?? parentOf(chosen[0].path);
    const stem = chosen.length === 1 ? chosen[0].name.replace(chosen[0].dir ? /$^/ : /\.[^.]+$/, "") : nameOf(dir).replace(":", "");
    setPopup({ kind: "pack", files: chosen.map((e) => e.path), dir, stem });
  };
  const unpack = (entry: Entry) => void act({ what: "unpack", archive: entry.path, dir: parentOf(entry.path), password: null });
  const shell = (verb: "properties" | "openas", path: string) => call("fx_shell", { path, verb }).catch((e) => setError(String(e)));
  const mark = (paths: string[], tag: string | null) => call("fx_tag", { paths, tag }).then(() => {
    setTick((n) => n + 1);
    void loadMarks();
  }, (e) => setError(String(e)));
  const send = (files: Entry[]) => {
    const paths = files.filter((f) => !f.dir).map((f) => f.path);
    addToShelf(paths);
    setPopup({ kind: "phone", count: paths.length });
  };
  const give = (files: Entry[]) => {
    use({ kind: "away" });
    call("fx_away_send", { files: files.map((f) => f.path) }).then(loadWays, (e) => setError(String(e)));
  };
  const other = tab && tab.panes.length > 1 ? folderOf(tab.panes[1 - tab.side]) : null;

  const showMenu = (e: MouseEvent, entry: Entry | null) => {
    e.preventDefault();
    const files = entry && !chosen.some((c) => c.path === entry.path) ? [entry] : chosen;
    const paths = files.map((f) => f.path);
    const hidden: Choice = { name: view.hidden ? tr("Не показывать скрытые", "Hide hidden files") : tr("Показывать скрытые", "Show hidden files"), go: () => setView({ ...view, hidden: !view.hidden }) };
    if (entry ? isFar(entry.path) : isFar(folder)) {
      return setMenu({
        x: e.clientX, y: e.clientY, items: entry ? [
          { name: tr("Открыть", "Open"), keys: "Enter", go: () => open(entry) },
          ...(entry.dir ? [{ name: tr("Открыть в новой вкладке", "Open in new tab"), go: () => openTab(entry.path) }] : []),
          null,
          { name: tr("Копировать", "Copy"), keys: "Ctrl+C", go: () => copy(false) },
          ...(other && !isFar(other) && other !== HOME && !tagOf(other) ? [{ name: tr("Скопировать в другую панель", "Copy to other pane"), go: () => void far({ what: "fetch", from: folder, names: farNames(files), to: other, look: false }) }] : []),
          null,
          { name: tr("Переименовать", "Rename"), keys: "F2", off: files.length > 1, go: rename },
          { name: tr("Удалить с сервера…", "Delete from server…"), keys: "Del", danger: true, go: () => remove(true) },
        ] : [
          { name: tr("Новая папка", "New folder"), keys: "Ctrl+Shift+N", go: () => void create("folder") },
          { name: tr("Вставить", "Paste"), keys: "Ctrl+V", go: () => void paste() },
          null,
          hidden,
        ],
      });
    }
    const items: Choice[] = entry ? [
      { name: tr("Открыть", "Open"), keys: "Enter", go: () => open(entry) },
      ...(entry.dir ? [{ name: tr("Открыть в новой вкладке", "Open in new tab"), go: () => openTab(entry.path) }] : [{ name: tr("Открыть с помощью…", "Open with…"), off: files.length > 1, go: () => void shell("openas", entry.path) }]),
      ...(files.length === 1 && ARCHIVE.test(entry.name) ? [{ name: tr("Распаковать сюда", "Extract here"), go: () => unpack(entry) }] : []),
      { name: tr("Упаковать в архив…", "Compress to archive…"), go: pack },
      { name: tr("Передать через интернет…", "Transfer over the internet…"), go: () => give(files) },
      { name: tr("Отправить на телефон…", "Send to phone…"), off: files.every((f) => f.dir), go: () => send(files) },
      ...(entry.dir ? [{ name: tr("Что занимает место", "What takes up space"), go: () => use({ kind: "map", folder: entry.path }) }, { name: tr("Найти одинаковые файлы", "Find duplicate files"), go: () => use({ kind: "same", folder: entry.path }) }] : []),
      { colours: entry.tag, pick: (tag) => void mark(paths, tag) },
      null,
      { name: tr("Вырезать", "Cut"), keys: "Ctrl+X", go: () => copy(true) },
      { name: tr("Копировать", "Copy"), keys: "Ctrl+C", go: () => copy(false) },
      ...(other && isFar(other) ? [{ name: tr("Отправить на сервер в другой панели", "Upload to server in other pane"), go: () => void far({ what: "put", files: paths, to: other }) }] : other && !same(other, folder) ? [
        { name: tr("Скопировать в другую панель", "Copy to other pane"), go: () => void act({ what: "copy", files: paths, to: other }) },
        { name: tr("Перенести в другую панель", "Move to other pane"), go: () => void act({ what: "move", files: paths, to: other }) },
      ] : []),
      { name: files.length > 1 ? tr("Копировать пути", "Copy paths") : tr("Копировать путь", "Copy path"), go: () => void call("copy_text", { text: paths.join("\r\n") }).catch((x) => setError(String(x))) },
      null,
      { name: files.length > 1 ? tr("Переименовать все…", "Rename all…") : tr("Переименовать", "Rename"), keys: "F2", go: rename },
      { name: tr("Удалить", "Delete"), keys: "Del", danger: true, go: () => remove(false) },
      null,
      ...(here?.everywhere ? [{ name: tr("Перейти к файлу", "Go to file"), go: () => show(entry.path) }] : []),
      { name: tr("Показать в Проводнике", "Show in Explorer"), go: () => void call("reveal", { path: entry.path }).catch((x) => setError(String(x))) },
      { name: tr("Свойства", "Properties"), go: () => void shell("properties", entry.path) },
    ] : [
      { name: tr("Новая папка", "New folder"), keys: "Ctrl+Shift+N", go: () => void create("folder") },
      { name: tr("Новый текстовый файл", "New text file"), go: () => void create("file") },
      null,
      { name: tr("Вставить", "Paste"), keys: "Ctrl+V", go: () => void paste() },
      { name: tr("Отменить", "Undo"), keys: "Ctrl+Z", off: !undo.undo, go: () => void act({ what: "undo" }) },
      null,
      hidden,
      { name: tr("Свойства папки", "Folder properties"), go: () => void shell("properties", folder) },
    ];
    setMenu({ x: e.clientX, y: e.clientY, items });
  };

  // Брошенное сюда: из другой программы, из другой панели или из этой же.
  const drop = useRef<(x: number, y: number, paths: string[]) => void>(() => {});
  drop.current = (x, y, paths) => {
    const to = document.elementFromPoint(x, y)?.closest<HTMLElement>("[data-drop]")?.dataset.drop;
    if (!to) return;
    if (isFar(to)) {
      setMenu({ x, y, items: [{ name: tr(`Отправить на сервер в «${nameOf(to)}»`, `Upload to server in “${nameOf(to)}”`), go: () => void far({ what: "put", files: paths, to }) }, null, { name: tr("Отмена", "Cancel"), go: () => {} }] });
      return;
    }
    const files = paths.filter((p) => !same(p, to));
    const moved = files.filter((p) => !same(parentOf(p), to));
    // Взяли и отпустили на том же месте.
    if (!files.length || (isDraggingOut() && !moved.length)) return;
    setMenu({
      x, y, items: [
        ...(moved.length ? [{ name: tr(`Перенести в «${nameOf(to)}»`, `Move to “${nameOf(to)}”`), go: () => void act({ what: "move", files: moved, to }) }] : []),
        { name: tr(`Скопировать в «${nameOf(to)}»`, `Copy to “${nameOf(to)}”`), go: () => void act({ what: "copy", files, to }) },
        null,
        { name: tr("Отмена", "Cancel"), go: () => {} },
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
    // Клавиши папок не должны ничего удалять из-под открытой карты.
    if (tool) {
      if (e.key === "Escape") setTool(null);
      return;
    }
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
      "Alt+ArrowUp": () => goTo(parentOf(folder)), "Alt+Enter": () => chosen[0] && !farChosen && shell("properties", chosen[0].path),
    };
    const run = map[combo];
    if (!run) return;
    e.preventDefault();
    // Удержанная клавиша не удаляет и не отменяет дальше.
    if (!e.repeat) void run();
  };

  const button = (title: string, icon: React.ReactNode, run: () => unknown, off = false, on?: boolean) => (
    <button title={title} aria-label={title} disabled={off} aria-pressed={on} onClick={() => void run()}>{icon}</button>
  );
  return (
    <div className="tm fx" onKeyDown={keys} onContextMenu={(e) => !(e.target instanceof HTMLInputElement) && e.preventDefault()} data-over={over ?? undefined}>
      <nav aria-label={tr("Места", "Places")}>
        <button aria-current={at === HOME ? "page" : undefined} onClick={() => goTo(HOME)}><House size={16} />{tr("Начало", "Home")}</button>
        {places?.folders.map((p) => {
          const Icon = ICONS[p.kind];
          return <button key={p.path} data-drop={p.path} title={p.path} className={over === p.path ? "is-over" : undefined} aria-current={same(at, p.path) ? "page" : undefined} onClick={() => goTo(p.path)} onAuxClick={(e) => e.button === 1 && openTab(p.path)}><Icon size={16} />{p.name}</button>;
        })}
        <hr />
        {places?.drives.map((d) => {
          const Icon = PLACE_ICONS[d.kind];
          return (
            <button key={d.path} data-drop={d.path} title={d.name} className={over === d.path ? "is-over" : undefined} aria-current={same(at, d.path) ? "page" : undefined} onClick={() => goTo(d.path)} onAuxClick={(e) => e.button === 1 && openTab(d.path)}>
              <Icon size={16} />{d.path.slice(0, 2)}{d.total > 0 && <small>{bytes(d.free)}</small>}
            </button>
          );
        })}
        <hr />
        {servers.map((s) => (
          <button
            key={s.address} data-drop={s.address} title={s.user ? tr(`${s.user} на ${s.name}`, `${s.user} on ${s.name}`) : s.name} className={over === s.address ? "is-over" : undefined} aria-current={same(at, s.address) ? "page" : undefined}
            onClick={() => goTo(s.address)} onAuxClick={(e) => e.button === 1 && openTab(s.address)}
            onContextMenu={(e) => {
              e.preventDefault();
              setMenu({
                x: e.clientX, y: e.clientY, items: [
                  { name: tr("Открыть", "Open"), go: () => goTo(s.address) },
                  { name: tr("Открыть в новой вкладке", "Open in new tab"), go: () => openTab(s.address) },
                  { name: tr("Сменить имя или пароль…", "Change username or password…"), go: () => setPopup({ kind: "need", address: s.address, need: { what: "signIn", user: s.user, wrong: false } }) },
                  null,
                  { name: tr("Убрать из списка", "Remove from list"), go: () => void call("fx_server_forget", { address: s.address }).then(loadServers, (x) => setError(String(x))) },
                ],
              });
            }}
          ><ServerIcon size={16} />{s.name}</button>
        ))}
        <button onClick={() => setPopup({ kind: "server" })}><Plus size={16} />{tr("Добавить сервер", "Add server")}</button>
        <button aria-current={tool?.kind === "away" ? "page" : undefined} onClick={() => use({ kind: "away" })}><ArrowLeftRight size={16} />{tr("Передача", "Transfer")}{ways > 0 && <small>{ways}</small>}</button>
        {marks.length > 0 && <hr />}
        {TAGS.filter((t) => marks.includes(t.key)).map((t) => <button key={t.key} aria-current={at === tagged(t.key) ? "page" : undefined} onClick={() => goTo(tagged(t.key))}><i className="fx-dot" style={{ background: t.colour }} />{t.name}</button>)}
      </nav>
      <main>
        {error && <p className="tm-error" role="alert">{error}</p>}
        <div className="fx-tabs" role="tablist">
          {tabs?.list.map((t) => {
            const name = t.panes.map((p) => (titleOf(folderOf(p)))).join(" | ");
            return (
              <div key={t.id} role="tab" tabIndex={-1} aria-selected={t.id === tabs.open} title={name} onPointerDown={(e) => { if (e.button !== 0) return; setTool(null); setTabs({ ...tabs, open: t.id }); }} onAuxClick={(e) => e.button === 1 && closeTab(t.id)}>
                <span>{name}</span>
                <button aria-label={tr(`Закрыть вкладку «${name}»`, `Close tab “${name}”`)} onPointerDown={(e) => e.stopPropagation()} onClick={() => closeTab(t.id)}><X size={12} /></button>
              </div>
            );
          })}
          <button title={tr("Новая вкладка (Ctrl+T)", "New tab (Ctrl+T)")} aria-label={tr("Новая вкладка", "New tab")} onClick={() => openTab(folder)}><Plus size={15} /></button>
        </div>
        {tool && (
          <div className="fx-tools fx-named">
            <h1>{TOOLS[tool.kind]}{"folder" in tool && <small>{tool.folder}</small>}</h1>
            {"folder" in tool && button(tr("Прочитать заново", "Refresh"), <RefreshCw size={15} />, () => { setGone(new Set()); setAgain((n) => n + 1); })}
            {button(tr("Вернуться к файлам (Esc)", "Back to files (Esc)"), <X size={16} />, () => setTool(null))}
          </div>
        )}
        {tool?.kind === "away" && <Transfers onError={setError} show={show} />}
        {tool?.kind === "map" && <Space key={tool.folder} folder={tool.folder} gone={gone} tick={again} show={show} remove={(path) => void act({ what: "remove", files: [path] })} onError={setError} />}
        {tool?.kind === "same" && <Twins key={tool.folder} folder={tool.folder} gone={gone} tick={again} show={show} remove={(files) => void act({ what: "twins", files })} onError={setError} />}
        {tool?.kind === "pair" && <Couple left={tool.left} right={tool.right} onError={setError} done={() => setTick((n) => n + 1)} />}
        <div className="fx-tools" hidden={Boolean(tool)}>
          {button(tr("Новая папка (Ctrl+Shift+N)", "New folder (Ctrl+Shift+N)"), <FolderPlus size={16} />, () => create("folder"), !into)}
          <hr />
          {button(tr("Вырезать (Ctrl+X)", "Cut (Ctrl+X)"), <Scissors size={16} />, () => copy(true), !chosen.length || farChosen)}
          {button(tr("Копировать (Ctrl+C)", "Copy (Ctrl+C)"), <Copy size={16} />, () => copy(false), !chosen.length)}
          {button(tr("Вставить (Ctrl+V)", "Paste (Ctrl+V)"), <ClipboardPaste size={16} />, paste, !into)}
          {button(tr("Переименовать (F2)", "Rename (F2)"), <Pencil size={16} />, rename, !chosen.length || (farChosen && chosen.length > 1))}
          {button(tr("Удалить (Del)", "Delete (Del)"), <Trash2 size={16} />, () => remove(false), !chosen.length)}
          {button(tr("Упаковать в архив", "Compress to archive"), <Archive size={16} />, pack, !chosen.length || farChosen)}
          <hr />
          {button(undo.undo ? tr(`Отменить: ${undo.undo}`, `Undo: ${undo.undo}`) : tr("Отменять нечего", "Nothing to undo"), <Undo2 size={16} />, () => act({ what: "undo" }), !undo.undo)}
          {button(undo.redo ? tr(`Вернуть: ${undo.redo}`, `Redo: ${undo.redo}`) : tr("Возвращать нечего", "Nothing to redo"), <Redo2 size={16} />, () => act({ what: "redo" }), !undo.redo)}
          <hr />
          {button(tr("Что занимает место", "What takes up space"), <PieChart size={16} />, () => use({ kind: "map", folder }), !near || Boolean(tagOf(folder)))}
          {button(tr("Найти одинаковые файлы", "Find duplicate files"), <CopyCheck size={16} />, () => use({ kind: "same", folder }), !near || Boolean(tagOf(folder)))}
          {button(tr("Сравнить и синхронизировать папки", "Compare and sync folders"), <FolderSync size={16} />, () => {
            const [left, right] = (tab?.panes ?? []).map(folderOf).map((f) => (/^(\\\\|[a-z]:)/i.test(f) ? f : ""));
            use({ kind: "pair", left: left ?? "", right: right ?? "" });
          })}
          {button(tr("Отправить на телефон", "Send to phone"), <Smartphone size={16} />, () => send(chosen), farChosen || !chosen.some((e) => !e.dir))}
          {button(tr("Передать через интернет", "Transfer over the internet"), <Globe size={16} />, () => give(chosen), !chosen.length || farChosen)}
          <span className="spacer" />
          {button(tr("Скрытые файлы (Ctrl+H)", "Hidden files (Ctrl+H)"), <Eye size={16} />, () => setView({ ...view, hidden: !view.hidden }), false, view.hidden)}
          {button(view.tiles ? tr("Списком", "List") : tr("Плитками", "Tiles"), view.tiles ? <List size={16} /> : <LayoutGrid size={16} />, () => setView({ ...view, tiles: !view.tiles }))}
          {button(tr("Две панели (F6)", "Two panes (F6)"), <Columns2 size={16} />, split, false, (tab?.panes.length ?? 1) > 1)}
          {button(tr("Предпросмотр", "Preview"), <PanelRight size={16} />, () => setView({ ...view, peek: !view.peek }), false, view.peek)}
        </div>
        <div className="fx-panes" hidden={Boolean(tool)}>
          {tab?.panes.map((p, side) => (
            <Pane
              key={p.id} pane={p} active={side === tab.side} places={places} view={view} cut={cut} tick={tick} made={made} naming={side === tab.side ? naming : null} setNaming={setNaming}
              rename={(entry, name) => void (isFar(entry.path) ? far({ what: "rename", at: folderOf(p), from: entry.name, to: name }) : act({ what: "rename", names: [[entry.path, name]] }))}
              onGo={(at) => changePane(p.id, (x) => go(x, at))} onStep={(by) => changePane(p.id, (x) => step(x, by))} onOpen={open} onNewTab={openTab}
              onActive={() => side !== tab.side && changeTab(tab.id, (t) => ({ ...t, side }))}
              onShown={(id, now) => setShown((all) => ({ ...all, [id]: now }))} onMenu={showMenu} onError={setError} onNeed={(address, need) => setPopup((now) => now ?? { kind: "need", address, need })}
            />
          ))}
          {view.peek && folder !== HOME && !isFar(folder) && <Preview entries={chosen} unpack={unpack} />}
        </div>
        <footer className="fx-foot">
          <span>{tool ? "" : folder !== HOME || here?.everywhere ? tr(`Объектов: ${here?.list.length.toLocaleString(language()) ?? 0}`, `Items: ${here?.list.length.toLocaleString(language()) ?? 0}`) : ""}{chosen.length > 0 && tr(` · выбрано ${chosen.length}${chosen.some((e) => !e.dir) ? `, ${bytes(chosen.reduce((sum, e) => sum + e.size, 0))}` : ""}`, ` · ${chosen.length} selected${chosen.some((e) => !e.dir) ? `, ${bytes(chosen.reduce((sum, e) => sum + e.size, 0))}` : ""}`)}</span>
          {jobs.map((j) => (
            <span key={j.id} className="fx-job">
              {j.title}
              {j.part !== null && j.part > 0 && <progress value={j.part} />}
              <button aria-label={tr("Остановить", "Stop")} title={tr("Остановить", "Stop")} onClick={() => void call("fx_stop", { id: j.id })}><X size={13} /></button>
            </span>
          ))}
        </footer>
      </main>
      {popup?.kind === "ask" && <Dialog title={tr("Удаление", "Delete")} action={tr("Удалить насовсем", "Delete permanently")} danger close={() => setPopup(null)} go={() => { setPopup(null); void act(popup.act, true); }}><p>{popup.text}</p></Dialog>}
      {popup?.kind === "askFar" && <Dialog title={tr("Удаление с сервера", "Delete from server")} action={tr("Удалить насовсем", "Delete permanently")} danger close={() => setPopup(null)} go={() => { setPopup(null); void far(popup.far, true); }}><p>{popup.text}</p></Dialog>}
      {popup?.kind === "server" && <ServerDialog close={() => setPopup(null)} done={(address) => { setPopup(null); void loadServers(); goTo(address); }} />}
      {popup?.kind === "need" && popup.need.what === "key" && <NewKey address={popup.address} print={popup.need.print} close={() => setPopup(null)} done={() => { setPopup(null); setTick((n) => n + 1); }} />}
      {popup?.kind === "need" && popup.need.what === "signIn" && (
        <SignIn
          key={String(popup.need.wrong)} {...popup.need} address={popup.address} close={() => setPopup(null)}
          done={(address) => { setPopup(null); void loadServers(); if (!same(folder, address)) goTo(address); setTick((n) => n + 1); }}
        />
      )}
      {popup?.kind === "password" && <Password key={popup.text} why={popup.text} close={() => setPopup(null)} go={(password) => { setPopup(null); void act({ ...popup.act, password }); }} />}
      {popup?.kind === "pack" && <PackDialog {...popup} close={() => setPopup(null)} go={(what) => { setPopup(null); void act(what); }} />}
      {popup?.kind === "phone" && (
        <Dialog title={tr("На телефон", "Send to phone")} close={() => setPopup(null)}>
          <p>{tr("Файлов на полке прибавилось: ", "Files added to the shelf: ")}{popup.count}{tr(". С телефона в той же сети Wi-Fi видно всё, что лежит на полке.", ". Your phone on the same Wi-Fi network can see everything on the shelf.")}</p>
          <PhonePanel onError={setError} />
        </Dialog>
      )}
      {popup?.kind === "names" && <NamesDialog {...popup} close={() => setPopup(null)} go={(names) => { setPopup(null); void act({ what: "rename", names }); }} />}
      {menu && <Menu {...menu} close={() => setMenu(null)} />}
    </div>
  );
}
