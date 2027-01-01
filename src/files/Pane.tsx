import { tr, language } from "../i18n";
// Одна панель: путь, поиск и список. Рисует только видимые строки.
import { KeyboardEvent, MouseEvent, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Cloud, HardDrive, House, RefreshCw, Search, Usb } from "lucide-react";
import { call, subscribe } from "../bridge";
import { useDragOut } from "../drag";
import { bytes } from "../format";
import { Picture } from "./pictures";
import { By, Chosen, Entry, Found, HOME, NONE, Need, Pane as PaneState, Places, Sort, TAGS, tagOf, choose, crumbs, folderOf, isFar, jump, keep, kindOf, parentOf, same, shown, sortBy, tidy, toEntry } from "./model";

export const PLACE_ICONS = { fixed: HardDrive, removable: Usb, network: Cloud, disc: HardDrive };
const time = { ru: new Intl.DateTimeFormat("ru", { day: "2-digit", month: "2-digit", year: "numeric", hour: "2-digit", minute: "2-digit" }), en: new Intl.DateTimeFormat("en", { day: "2-digit", month: "2-digit", year: "numeric", hour: "2-digit", minute: "2-digit" }) };
export const when = (ms: number) => (ms > 0 ? time[language()].format(ms) : "");

const ROW = 30;
const TILE = { width: 122, height: 134 };
const SPARE = 6;
/** Столько последних папок видно в пути, остальные — под «…». */
const CRUMBS = 4;

/** Что панель сейчас показывает: этим пользуются кнопки и меню окна. */
export type Shown = { folder: string; list: Entry[]; all: Entry[]; chosen: Entry[]; everywhere: boolean };
export type View = { tiles: boolean; hidden: boolean };
export type PaneProps = {
  pane: PaneState;
  active: boolean;
  places: Places | null;
  view: View;
  cut: ReadonlySet<string>;
  /** Растёт, когда список пора перечитать. */
  tick: number;
  /** Что выделить после дела. */
  made: string[];
  naming: string | null;
  setNaming: (path: string | null) => void;
  rename: (entry: Entry, name: string) => void;
  onGo: (folder: string) => void;
  onStep: (by: 1 | -1) => void;
  onOpen: (entry: Entry) => void;
  onNewTab: (folder: string) => void;
  onActive: () => void;
  onShown: (id: number, shown: Shown) => void;
  onMenu: (e: MouseEvent, entry: Entry | null) => void;
  onError: (text: string) => void;
  /** Сервер просит войти или признать его ключ. */
  onNeed: (address: string, need: Need) => void;
};

function Name({ entry, done }: { entry: Entry; done: (name: string | null) => void }) {
  const input = useRef<HTMLInputElement>(null);
  const over = useRef(false);
  const end = (name: string | null) => {
    if (over.current) return;
    over.current = true;
    done(name);
  };
  useEffect(() => {
    const dot = entry.dir ? -1 : entry.name.lastIndexOf(".");
    input.current?.focus();
    input.current?.setSelectionRange(0, dot > 0 ? dot : entry.name.length);
  }, []);
  return (
    <input
      ref={input} className="fx-rename" defaultValue={entry.name} aria-label={tr("Новое имя", "New name")} spellCheck={false}
      onPointerDown={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()}
      onBlur={(e) => end(e.target.value)}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Enter") end(e.currentTarget.value);
        if (e.key === "Escape") end(null);
      }}
    />
  );
}

function Home({ places, onGo }: { places: Places | null; onGo: (folder: string) => void }) {
  if (!places) return null;
  return (
    <div className="tm-scroll fx-home">
      <h2>{tr("Диски", "Disks")}</h2>
      <div>
        {places.drives.map((d) => {
          const Icon = PLACE_ICONS[d.kind];
          return (
            <button key={d.path} data-drop={d.path} onClick={() => onGo(d.path)}>
              <Icon size={26} strokeWidth={1.5} />
              <span>
                <b>{d.name || tr("Диск", "Disk")} ({d.path.slice(0, 2)})</b>
                {d.total > 0 && <i className={d.free / d.total < 0.1 ? "is-low" : undefined}><s style={{ width: `${100 - (d.free / d.total) * 100}%` }} /></i>}
                <small>{d.total > 0 ? tr(`свободно ${bytes(d.free)} из ${bytes(d.total)}`, `${bytes(d.free)} free of ${bytes(d.total)}`) : tr("нет диска", "no disk")}</small>
              </span>
            </button>
          );
        })}
      </div>
    </div>
  );
}

const Dot = ({ tag }: { tag: number }) => TAGS[tag - 1] ? <i className="fx-dot" title={TAGS[tag - 1].name} style={{ background: TAGS[tag - 1].colour }} /> : null;
const COLUMNS = (): [By, string][] => [["name", tr("Имя", "Name")], ["modified", tr("Изменён", "Modified")], ["kind", tr("Вид", "Type")], ["size", tr("Размер", "Size")]];

export function Pane({ pane, active, places, view, cut, tick, made, naming, setNaming, rename, onGo, onStep, onOpen, onNewTab, onActive, onShown, onMenu, onError, onNeed }: PaneProps) {
  const folder = folderOf(pane);
  const [all, setAll] = useState<Entry[] | null>(null);
  const [broken, setBroken] = useState("");
  const [query, setQuery] = useState("");
  const [everywhere, setEverywhere] = useState(false);
  const [found, setFound] = useState<Found | null>(null);
  const [sort, setSort] = useState<Sort>({ by: "name", down: false });
  const [chosen, setChosen] = useState<Chosen>(NONE);
  const [typing, setTyping] = useState<string | null>(null);
  const [box, setBox] = useState({ top: 0, height: 0, width: 0 });
  const scroll = useRef<HTMLDivElement>(null);
  const find = useRef<HTMLInputElement>(null);
  const letters = useRef({ text: "", at: 0 });
  const dragOut = useDragOut(onError);
  const searching = everywhere && Boolean(query.trim());
  /** Файлы из разных папок: найденное или помеченное. */
  const tag = tagOf(folder);
  const scattered = searching || Boolean(tag);

  // Ответ о прошлой папке не должен лечь в новую.
  const asked = useRef(0);
  const read = useCallback(async () => {
    const n = ++asked.current;
    if (folder === HOME) return setAll([]);
    try {
      const far = isFar(folder) ? await call("fx_far_list", { folder }) : null;
      const rows = far ? far.rows : await call("fx_list", { folder });
      if (n !== asked.current) return;
      setAll(rows.map((r) => toEntry(tag ? null : folder, r)));
      setBroken(!far?.need ? "" : far.need.what === "key" ? tr("Сервер пока незнаком", "Unknown server") : tr("Нужно войти", "Sign in required"));
      if (far?.need) onNeed(folder, far.need);
    } catch (e) {
      if (n !== asked.current) return;
      setAll([]);
      setBroken(String(e));
    }
  }, [folder]);
  const before = useRef(folder);
  useEffect(() => {
    // Вышли наверх: выделяется папка, из которой вышли.
    const from = before.current;
    before.current = folder;
    setAll(null);
    setQuery("");
    setEverywhere(false);
    setTyping(null);
    const inside = from !== folder && same(parentOf(from), folder) ? from : null;
    setChosen(inside ? { set: new Set([inside]), anchor: inside, at: inside } : NONE);
    scroll.current?.scrollTo(0, 0);
    void read();
  }, [folder]);
  useEffect(() => void (tick && read()), [tick]);

  // Следит за папкой, только пока окно видно.
  useEffect(() => {
    // Серверы об изменениях не сообщают: их папка перечитывается по F5 и после своих дел.
    if (isFar(folder)) return;
    const watch = () => {
      if (!document.hidden) void read();
      void call("fx_watch", { pane: pane.id, folder: document.hidden || folder === HOME ? null : folder }).catch(() => {});
    };
    if (folder !== HOME) void call("fx_watch", { pane: pane.id, folder }).catch(() => {});
    document.addEventListener("visibilitychange", watch);
    const stop = subscribe<string>("fx-changed", (dir) => same(dir, folder) && void read());
    return () => {
      document.removeEventListener("visibilitychange", watch);
      stop();
      void call("fx_watch", { pane: pane.id, folder: null }).catch(() => {});
    };
  }, [folder]);

  useEffect(() => {
    if (!everywhere) return;
    const stop = subscribe<Found>("fx-found", setFound);
    return () => {
      stop();
      setFound(null);
      void call("fx_find", { typed: "" }).catch(() => {});
    };
  }, [everywhere]);
  useEffect(() => {
    if (!everywhere) return;
    const timer = setTimeout(() => void call("fx_find", { typed: query }).catch((e) => onError(String(e))), 150);
    return () => clearTimeout(timer);
  }, [everywhere, query]);

  const list = useMemo(() => {
    if (!searching) return shown(all ?? [], query, sort, view.hidden);
    // Порядок поиска: лучшее сверху.
    return found && found.typed === query ? found.rows.map((r) => toEntry(null, r)) : [];
  }, [all, query, sort, view.hidden, searching, found]);
  useEffect(() => setChosen((c) => (all && !(searching && found?.typed !== query) ? keep(c, list) : c)), [list]);
  useEffect(() => {
    const there = list.filter((e) => made.some((m) => same(m, e.path)));
    if (there.length) setChosen({ set: new Set(there.map((e) => e.path)), anchor: there[0].path, at: there[0].path });
  }, [made, list.length]);
  const picked = useMemo(() => list.filter((e) => chosen.set.has(e.path)), [list, chosen.set]);
  useEffect(() => onShown(pane.id, { folder, list, all: all ?? [], chosen: picked, everywhere: scattered }), [folder, list, picked, scattered]);

  // Что видно.
  useLayoutEffect(() => {
    const el = scroll.current;
    if (!el) return;
    const measure = () => setBox({ top: el.scrollTop, height: el.clientHeight, width: el.clientWidth });
    measure();
    const watcher = new ResizeObserver(measure);
    watcher.observe(el);
    el.addEventListener("scroll", measure, { passive: true });
    return () => {
      watcher.disconnect();
      el.removeEventListener("scroll", measure);
    };
  }, [folder === HOME && !searching]);
  const across = view.tiles ? Math.max(1, Math.floor((box.width - 24) / TILE.width)) : 1;
  const tall = view.tiles ? TILE.height : ROW;
  const from = Math.max(0, Math.floor(box.top / tall) - SPARE) * across;
  const to = Math.min(list.length, (Math.ceil((box.top + box.height) / tall) + SPARE) * across);
  const reach = (index: number) => {
    const el = scroll.current;
    if (!el) return;
    const top = Math.floor(index / across) * tall;
    if (top < el.scrollTop) el.scrollTop = top;
    else if (top + tall > el.scrollTop + el.clientHeight - 14) el.scrollTop = top + tall - el.clientHeight + 14;
  };
  useEffect(() => {
    const index = list.findIndex((e) => e.path === chosen.at);
    if (index >= 0) reach(index);
  }, [chosen.at, all]);
  // Клавиши идут списку той панели, с которой работают.
  useEffect(() => {
    if (active && !naming && !(document.activeElement instanceof HTMLInputElement)) scroll.current?.focus({ preventScroll: true });
  }, [active, naming, folder, all === null]);

  const keys = (e: KeyboardEvent) => {
    if (e.altKey) return;
    const at = list.findIndex((x) => x.path === chosen.at);
    const page = Math.max(1, Math.floor(box.height / tall) - 1) * across;
    const move: Record<string, number> = { ArrowDown: at + across, ArrowUp: at - across, PageDown: at + page, PageUp: at - page, Home: 0, End: list.length - 1, ...(view.tiles ? { ArrowRight: at + 1, ArrowLeft: at - 1 } : {}) };
    if (e.key in move && list.length) {
      e.preventDefault();
      const next = at < 0 && e.key !== "End" ? 0 : Math.min(list.length - 1, Math.max(0, move[e.key]));
      setChosen(e.ctrlKey && !e.shiftKey ? { ...chosen, at: list[next].path } : choose(chosen, list, next, { shift: e.shiftKey }));
    } else if (e.key === " " && !letters.current.text && at >= 0) {
      e.preventDefault();
      setChosen(choose(chosen, list, at, { ctrl: e.ctrlKey }));
    } else if (e.key === "Enter" && !e.ctrlKey) {
      e.preventDefault();
      if (picked.length === 1) onOpen(picked[0]);
      else picked.filter((x) => !x.dir).slice(0, 15).forEach(onOpen);
    } else if (e.key === "Escape") {
      if (query) setQuery("");
      else setChosen(NONE);
    } else if (e.ctrlKey && e.code === "KeyA") {
      e.preventDefault();
      setChosen({ ...chosen, set: new Set(list.map((x) => x.path)) });
    } else if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && list.length) {
      const now = Date.now();
      const text = (now - letters.current.at < 900 ? letters.current.text : "") + e.key;
      letters.current = { text, at: now };
      setTimeout(() => Date.now() - letters.current.at >= 900 && (letters.current.text = ""), 950);
      const next = jump(list, Math.max(0, at), text);
      if (next >= 0) setChosen(choose(NONE, list, next, {}));
    }
  };

  const rowProps = (entry: Entry, index: number) => {
    const inside = chosen.set.has(entry.path);
    const paths = inside ? picked.map((x) => x.path) : [entry.path];
    const drag = naming === entry.path || isFar(entry.path) ? null : dragOut(paths, null);
    return {
      "data-drop": entry.dir ? entry.path : undefined,
      className: [view.tiles ? "fx-tile" : "fx-row", inside && "is-chosen", chosen.at === entry.path && "is-at", (entry.hidden || cut.has(entry.path)) && "is-faint"].filter(Boolean).join(" "),
      onPointerDown: (e: React.PointerEvent) => {
        drag?.onPointerDown(e);
        if (e.button === 1 && entry.dir) {
          e.preventDefault();
          return onNewTab(entry.path);
        }
        // Уже выделенное не сбрасывается сразу: его могли взять, чтобы потащить.
        if (!inside || e.ctrlKey || e.shiftKey) setChosen(choose(chosen, list, index, { ctrl: e.ctrlKey, shift: e.shiftKey }));
      },
      onPointerMove: drag?.onPointerMove,
      onClick: (e: MouseEvent) => {
        if (inside && !e.ctrlKey && !e.shiftKey && picked.length > 1) setChosen(choose(NONE, list, index, {}));
      },
      onDoubleClick: () => onOpen(entry),
      onContextMenu: (e: MouseEvent) => {
        e.stopPropagation();
        onMenu(e, entry);
      },
    };
  };
  const title = (entry: Entry) => naming === entry.path
    ? <Name entry={entry} done={(name) => { setNaming(null); if (name && name !== entry.name) rename(entry, name); }} />
    : <span className="fx-name">{entry.name}</span>;

  const way = crumbs(folder);
  const address = (text: string) => {
    setTyping(null);
    // В набранном адресе бывает пароль: программа убирает его к Windows и отвечает адресом без него.
    if (isFar(tidy(text))) call("fx_server_enter", { address: tidy(text), user: null, password: null, keep: false }).then(onGo, (e) => onError(String(e)));
    else onGo(tidy(text));
  };
  return (
    <section className={active ? "fx-pane is-active" : "fx-pane"} onPointerDownCapture={onActive} data-pane={pane.id}>
      <div className="fx-way">
        <button title={tr("Назад (Alt+←)", "Back (Alt+←)")} aria-label={tr("Назад", "Back")} disabled={pane.at === 0} onClick={() => onStep(-1)}><ArrowLeft size={16} /></button>
        <button title={tr("Вперёд (Alt+→)", "Forward (Alt+→)")} aria-label={tr("Вперёд", "Forward")} disabled={pane.at === pane.trail.length - 1} onClick={() => onStep(1)}><ArrowRight size={16} /></button>
        <button title={tr("Наверх (Alt+↑)", "Up (Alt+↑)")} aria-label={tr("Наверх", "Up")} disabled={folder === HOME} onClick={() => onGo(parentOf(folder))}><ArrowUp size={16} /></button>
        <button title={tr("Обновить (F5)", "Refresh (F5)")} aria-label={tr("Обновить", "Refresh")} onClick={() => void read()}><RefreshCw size={14} /></button>
        {typing === null ? (
          <div className="fx-crumbs" onClick={(e) => e.target === e.currentTarget && setTyping(folder)} title={tr("Щёлкните по пустому месту, чтобы ввести путь", "Click the empty area to enter a path")}>
            <button aria-label={tr("Начало", "Home")} onClick={() => onGo(HOME)}><House size={14} /></button>
            {way.length > CRUMBS && <button title={folder} aria-label={tr("Ввести путь", "Enter path")} onClick={() => setTyping(folder)}>…</button>}
            {way.slice(-CRUMBS).map((c) => <button key={c.path} data-drop={c.path} onClick={() => onGo(c.path)}>{c.name}</button>)}
          </div>
        ) : (
          <input
            className="fx-address" autoFocus value={typing} aria-label={tr("Путь", "Path")} spellCheck={false} onChange={(e) => setTyping(e.target.value)} onFocus={(e) => e.target.select()} onBlur={() => setTyping(null)}
            onKeyDown={(e) => { e.stopPropagation(); if (e.key === "Enter") address(typing); if (e.key === "Escape") setTyping(null); }}
          />
        )}
        <label className="tm-find">
          <Search size={14} />
          <input
            ref={find} type="search" value={query} placeholder={everywhere ? tr("Поиск по дискам", "Search disks") : tr("Поиск", "Search")} aria-label={tr("Поиск", "Search")} data-find onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              e.stopPropagation();
              if (e.key === "Escape") { setQuery(""); scroll.current?.focus(); }
              if ((e.key === "ArrowDown" || e.key === "Enter") && list.length) { e.preventDefault(); setChosen(choose(NONE, list, 0, {})); scroll.current?.focus(); }
            }}
          />
        </label>
        <button className="fx-scope" aria-pressed={everywhere} title={tr("Искать на всех дисках, а не только в этой папке", "Search all disks, not just this folder")} onClick={() => { setEverywhere(!everywhere); find.current?.focus(); }}>{tr("Везде", "Everywhere")}</button>
      </div>
      {everywhere && <p className="fx-hint">{!query.trim() ? tr("Можно уточнить: вид:картинки размер:>10мб дата:неделя", "Refine search: type:pictures size:>10mb date:week") : found?.reading != null ? tr(`Диски читаются в первый раз, известно имён: ${found.reading.toLocaleString(language())}`, `Scanning disks for the first time, names indexed: ${found.reading.toLocaleString(language())}`) : found && found.typed === query ? tr(`Найдено: ${list.length === 5000 ? tr("больше 5000", "more than 5,000") : list.length}`, `Found: ${list.length === 5000 ? tr("больше 5000", "more than 5,000") : list.length}`) : tr("Ищу…", "Searching…")}</p>}
      {folder === HOME && !searching ? <Home places={places} onGo={onGo} /> : (
        <>
          {!view.tiles && (
            <div className={scattered ? "fx-row is-head is-found" : "fx-row is-head"}>
              {COLUMNS().map(([by, name]) => scattered ? <span key={by}>{by === "kind" ? tr("Папка", "Folder") : name}</span> : (
                <button key={by} aria-pressed={sort.by === by} onClick={() => setSort(sortBy(sort, by))}>{name}{sort.by === by && (sort.down ? <ArrowDown size={12} /> : <ArrowUp size={12} />)}</button>
              ))}
            </div>
          )}
          <div
            ref={scroll} className="fx-list" tabIndex={0} role="listbox" aria-multiselectable aria-label={tr("Файлы", "Files")} data-drop={scattered ? undefined : folder} onKeyDown={keys}
            onPointerDown={(e) => { if (!(e.target as Element).closest(".fx-row, .fx-tile") && !e.ctrlKey) setChosen(NONE); }}
            onContextMenu={(e) => { if (!scattered) onMenu(e, null); }}
          >
            <div style={{ height: Math.ceil(list.length / across) * tall }}>
              <div className={view.tiles ? "fx-tiles" : undefined} style={{ translate: `0 ${(from / across) * tall}px`, gridTemplateColumns: view.tiles ? `repeat(${across}, minmax(0, 1fr))` : undefined }}>
                {list.slice(from, to).map((entry, i) => {
                  const props = rowProps(entry, from + i);
                  if (view.tiles) return <div key={entry.path} role="option" aria-selected={chosen.set.has(entry.path)} title={entry.name} {...props}><Picture entry={entry} size={76} /><Dot tag={entry.tag} />{title(entry)}</div>;
                  return (
                    <div key={entry.path} role="option" aria-selected={chosen.set.has(entry.path)} title={scattered ? entry.path : undefined} {...props} className={scattered ? `${props.className} is-found` : props.className}>
                      <span><Picture entry={entry} size={17} />{title(entry)}<Dot tag={entry.tag} />{entry.away && <Cloud size={12} aria-label={tr("Только в облаке", "Cloud only")} />}</span>
                      <span>{when(entry.modified)}</span>
                      <span title={scattered ? parentOf(entry.path) : undefined}>{scattered ? parentOf(entry.path) : kindOf(entry)}</span>
                      <span>{entry.dir ? "" : bytes(entry.size)}</span>
                    </div>
                  );
                })}
              </div>
            </div>
            {!list.length && <p className="tm-empty">{broken || (all === null && isFar(folder) ? tr("Подключаюсь…", "Connecting…") : all === null || (searching && found?.typed !== query) ? "" : query ? tr("Ничего не нашлось", "No matches") : tr("Здесь пусто", "This folder is empty"))}</p>}
          </div>
        </>
      )}
    </section>
  );
}
