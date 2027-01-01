import { locale, tr } from "../i18n";
// Свои Пуск и Поиск: одно окно, два вида.
import { CSSProperties, KeyboardEvent, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { AppWindow, ArrowLeft, ChevronLeft, ChevronRight, Clock3, Download, FileText, Files, Folder, Image, LayoutGrid, Lock, LogOut, Moon, Music, Music2, Pause, Pin as PinIcon, PinOff, Play, Power, RotateCcw, Search, Settings, Settings2, ShieldAlert, SkipBack, SkipForward, UserRound, Video, X, Zap } from "lucide-react";
import QRCode from "qrcode";
import { Account, Found, Recent, announce, call, subscribe } from "../bridge";
import type { Result } from "../commands";
import { useSettings } from "../settings";
import { effectiveGlassOpacity, useGlass, visibleGlassShape } from "../glass";
import { openSettings } from "../settingsPage";
import { formatClock, isLight } from "../behavior";
import { Kind, useSearch } from "../useSearch";
import { useResultSelection } from "../useResultSelection";
import { useTrack } from "../useTrack";
import { coverColor } from "../wave";
import { ago } from "../tabs/PhoneLink";
import { AppIcon, iconSource, toneOf } from "./AppIcon";
import type { Pin } from "./groups";
import { hasPin, pinIndex, pinLaunch, pinsOf, pinTarget, reorderPin, togglePin, updatePins, type PinScope } from "./pins";
import { SearchOverview, pinnedSearchResult } from "./SearchOverview";
import "./start.css";

type View = "start" | "search";
type Card = "power" | "account";
type Menu = { app: Found; x: number; y: number };

const WHOLE = { gridColumn: "1 / -1" };
const greeting = (hour: number) => (hour < 5 ? tr("Доброй ночи", "Good night") : hour < 12 ? tr("Доброе утро", "Good morning") : hour < 18 ? tr("Добрый день", "Good afternoon") : tr("Добрый вечер", "Good evening"));

/** Буква раздела в списке всех программ. */
export const sectionOf = (name: string) => {
  const first = name.trim()[0]?.toUpperCase() ?? "#";
  return /\p{L}/u.test(first) ? first : "#";
};

const kinds = (): [Kind, string, typeof AppWindow][] => [["apps", tr("Программы", "Apps"), AppWindow], ["files", tr("Файлы", "Files"), Files], ["commands", tr("Команды", "Commands"), Zap]];
const FOLDERS: Record<string, [typeof Folder, string, () => string]> = {
  "shell:Personal": [FileText, "#6d8fc9", () => tr("Документы", "Documents")],
  "shell:Downloads": [Download, "#3aa676", () => tr("Загрузки", "Downloads")],
  "shell:My Pictures": [Image, "#3b9fe8", () => tr("Изображения", "Pictures")],
  "shell:My Music": [Music, "#e8743b", () => tr("Музыка", "Music")],
  "shell:My Video": [Video, "#9a62e8", () => tr("Видео", "Videos")],
};

/** «Очистить» прячет открытое раньше только здесь: список самой Windows не трогается. */
const CLEARED = "start-recent-since";

export function StartMenu() {
  const { settings } = useSettings();
  const dock = settings.dock;
  const { requested, painted, putGlass } = useGlass(settings);
  const root = useRef<HTMLDivElement>(null);
  const latest = useRef(dock);
  latest.current = dock;
  const input = useRef<HTMLInputElement>(null);
  const [view, setView] = useState<View>("start");
  const [shown, setShown] = useState(false);
  const [query, setQuery] = useState("");
  // Плитки сперва выезжают, размытие встаёт под ними потом.
  const [settled, setSettled] = useState(false);
  useEffect(() => {
    if (!shown) return setSettled(false);
    const timer = setTimeout(() => setSettled(true), 190);
    return () => clearTimeout(timer);
  }, [shown]);
  const measureGlass = () => {
    const isles = requested && settled && shown ? root.current?.querySelectorAll<HTMLElement>(".start-isle") ?? [] : [];
    putGlass(Array.from(isles, visibleGlassShape).filter((shape) => shape !== null), window.devicePixelRatio);
  };
  const glassMeasure = useRef(measureGlass);
  glassMeasure.current = measureGlass;
  useLayoutEffect(() => glassMeasure.current());
  useEffect(() => {
    const update = () => glassMeasure.current();
    const observer = new ResizeObserver(update);
    if (root.current) observer.observe(root.current);
    window.addEventListener("resize", update);
    window.addEventListener("scroll", update, true);
    let resolution: MediaQueryList;
    const watchScale = () => {
      resolution?.removeEventListener("change", watchScale);
      resolution = matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
      resolution.addEventListener("change", watchScale);
      update();
    };
    watchScale();
    return () => { observer.disconnect(); window.removeEventListener("resize", update); window.removeEventListener("scroll", update, true); resolution.removeEventListener("change", watchScale); };
  }, []);
  const [armed, setArmed] = useState("");
  const [qr, setQr] = useState("");
  const [all, setAll] = useState(false);
  const [card, setCard] = useState<Card | null>(null);
  const [kind, setKind] = useState<Kind | null>(null);
  const [added, setAdded] = useState<Found[]>([]);
  const [wallpaper, setWallpaper] = useState({ key: "", picture: "" });
  const paper = useRef("");
  const [since, setSince] = useState(() => Number(localStorage.getItem(CLEARED)) || 0);
  const [menu, setMenu] = useState<Menu | null>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  // Fit the real translated menu, including independent pin actions and arrows.
  useLayoutEffect(() => {
    if (!menu || !menuRef.current) return;
    const rect = menuRef.current.getBoundingClientRect();
    const x = Math.max(4, Math.min(menu.x, window.innerWidth - rect.width - 4));
    const y = Math.max(4, Math.min(menu.y, window.innerHeight - rect.height - 4));
    if (x !== menu.x || y !== menu.y) setMenu({ ...menu, x, y });
  });
  const menuOpen = menu !== null;
  useEffect(() => {
    if (menuOpen) menuRef.current?.querySelector("button")?.focus({ preventScroll: true });
    else if (shown) input.current?.focus({ preventScroll: true });
  }, [menuOpen]);
  const [apps, setApps] = useState<Found[]>([]);
  const [recent, setRecent] = useState<Recent[]>([]);
  const [account, setAccount] = useState<Account | null>(null);
  const [error, setError] = useState("");
  const fail = useCallback((e: unknown) => setError(String(e)), []);

  const hide = useCallback(() => {
    setShown(false);
    setMenu(null);
    setCard(null);
    // Окно убирается, когда закрытие доиграет.
    setTimeout(() => void call("start_hidden"), 130);
  }, []);
  useEffect(() => {
    const open = (next: View) => {
      setView(next === "search" ? "search" : "start");
      setQuery("");
      setKind(null);
      setAll(latest.current.startFirst === "all");
      setError("");
      setShown(true);
      setTimeout(() => input.current?.focus(), 30);
      void call("all_apps").then(setApps, fail);
      void call("recent_files").then(setRecent, fail);
      if (next !== "search") {
        void call("account").then(setAccount, fail);
        void call("apps_added").then(setAdded, fail);
        void call("wallpaper", { known: paper.current }).then((next) => {
          if (!next) return;
          paper.current = next.key;
          setWallpaper(next);
        }, fail);
      }
    };
    void call("start_view").then(open);
    const stops = [subscribe<View>("start-show", open), subscribe("start-hide", hide)];
    return () => stops.forEach((stop) => stop());
  }, []);
  useEffect(() => {
    setArmed("");
    setQr("");
  }, [query, kind]);

  const openTab = useCallback((tab: string) => announce("open-tab", tab), []);
  const results = useSearch(query, openTab, fail, view === "search" ? dock.searchCount : 8, kind);
  const { selected, select, move: moveSelection } = useResultSelection(results, JSON.stringify([query, kind]));
  const listed = query || kind === "commands";

  const run = async (result: Result, admin = false, folder = false) => {
    if (result.confirm && armed !== result.id) return setArmed(result.id);
    try {
      if (result.qr) return setQr(await QRCode.toDataURL(result.qr, { margin: 2, width: 280 }));
      hide();
      await result.run({ admin, folder });
    } catch (e) {
      fail(e);
    }
  };
  const open = (target: string, admin = false) => {
    hide();
    void call("open_target", { target, admin }).catch(fail);
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      if (menu || card) {
        setMenu(null);
        setCard(null);
      } else if (query) setQuery("");
      else if (kind) setKind(null);
      else if (all && dock.startFirst === "pins") setAll(false);
      else hide();
    } else if (menu || card) {
      // Let the focused menu button receive Enter, never run a search hit.
      return;
    } else if (e.key === "Backspace" && !query && kind) {
      setKind(null);
    } else if (listed && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
      e.preventDefault();
      moveSelection(e.key === "ArrowDown" ? 1 : -1);
    } else if (listed && e.key === "Enter" && results[selected]) {
      e.preventDefault();
      void run(results[selected], e.ctrlKey && e.shiftKey, e.ctrlKey && !e.shiftKey);
    }
  };

  // У Пуска — собственный список, даже если он пуст.
  const pins = dock.startPins;
  const pinned = (target: string) => hasPin(pins, target);
  const pinAction = (scope: PinScope, app: Found) => void togglePin(scope, pinsOf(dock, scope), app).catch(fail);
  const sections = useMemo(() => {
    const map = new Map<string, Found[]>();
    for (const app of apps) map.set(sectionOf(app.name), [...(map.get(sectionOf(app.name)) ?? []), app]);
    return [...map];
  }, [apps]);
  const context = (app: Found) => (e: React.MouseEvent) => {
    e.preventDefault();
    setMenu({ app, x: e.clientX, y: e.clientY });
  };

  const files = dock.recent ? recent.filter((f) => f.time > since) : [];
  const clear = () => {
    localStorage.setItem(CLEARED, String(Date.now()));
    setSince(Date.now());
  };
  // Поставленное недавно стоит третьим рядом, пока для него есть место.
  const fresh = dock.startFresh && pins.length <= 2 * dock.startColumns ? added.filter((app) => !pinned(app.target)) : [];

  // Значки находок: у Поиска свой размер, у Пуска — как у его плиток.
  const zoom = (view === "search" ? dock.searchIcon : dock.startIcon) / 100;
  const tile = { zoom, names: view === "search" || dock.startNames };
  const chosen = kinds().find(([id]) => id === kind);
  const field = (
    <label className="start-field start-isle">
      <Search size={18} />
      {chosen && <button className="start-kind" aria-label={tr(`Искать везде, а не только: ${chosen[1]}`, `Search everywhere, not just ${chosen[1]}`)} onClick={() => setKind(null)}>{chosen[1]}<X size={12} /></button>}
      <input ref={input} value={query} placeholder={chosen ? tr("Что найти?", "Search here…") : tr("Программы, файлы, расчёты, команды…", "Apps, files, calculations, commands…")} aria-label={tr("Поиск", "Search")} onChange={(e) => setQuery(e.target.value)} />
    </label>
  );
  const found = qr ? (
    <div className="start-qr"><img src={qr} alt={tr("QR-код", "QR code")} /></div>
  ) : results.length ? (
    <ul className="start-found">
      {results.map((result, i) => (
        <li key={result.id}>
          <button
            ref={i === selected ? (row) => row?.scrollIntoView({ block: "nearest" }) : undefined}
            className={i === selected ? "is-selected" : undefined}
            onPointerMove={() => select(i)}
            onClick={() => void run(result)}
            onContextMenu={result.source === "apps" && result.target ? context({ name: result.title, target: result.target, game_url: result.gameUrl }) : undefined}
          >
            <span className="start-icon">{result.target ? <LazyIcon target={result.target} game={result.source === "apps" ? result.gameUrl : undefined} size={Math.round(24 * zoom)} /> : <result.icon size={Math.round(20 * zoom)} />}</span>
            <b className="line">{result.title}</b>
            {view === "search" && pinnedSearchResult(dock.searchPins, result) && (
              <span className="search-pin-marker" role="img" aria-label={tr("Закреплено в Поиске", "Pinned in Search")} title={tr("Закреплено в Поиске", "Pinned in Search")}><PinIcon size={15} /></span>
            )}
            <small className="line">{armed === result.id ? tr("Нажмите ещё раз", "Press again") : result.hint}</small>
          </button>
        </li>
      ))}
    </ul>
  ) : <p className="start-empty">{tr("Ничего не нашлось", "No results")}</p>;
  const tiled = view === "start" && dock.startApps === "grid";
  const everyApp = (
    <div className="start-all">
      {sections.map(([letter, list]) => (
        <div key={letter}>
          <h3>{letter}</h3>
          <div className={tiled ? "start-tiles" : undefined}>
            {list.map((app) => tiled ? (
              <button key={app.target} className="start-app" title={app.name} onClick={() => open(app.game_url || app.target)} onContextMenu={context(app)}>
                <span className="start-tile"><LazyIcon target={app.target} game={app.game_url} size={Math.round(34 * zoom)} /></span>
                {dock.startNames && <span className="start-name">{app.name}</span>}
              </button>
            ) : (
              <button key={app.target} onClick={() => open(app.game_url || app.target)} onContextMenu={context(app)}>
                <LazyIcon target={app.target} game={app.game_url} size={Math.round(24 * zoom)} /><span className="line">{app.name}</span>
              </button>
            ))}
          </div>
        </div>
      ))}
    </div>
  );
  const fileList = files.length ? (
    <div className="start-recent">
      {files.map((file) => (
        <button key={file.path} title={file.path} onClick={() => open(file.path)}>
          <span className="start-tile is-small"><AppIcon app="" exe={file.path} size={22} /></span>
          <span className="start-names"><b className="line">{file.name}</b><small>{ago(file.time, Date.now())}</small></span>
        </button>
      ))}
    </div>
  ) : <p className="start-empty">{tr("Здесь появятся файлы, которые вы открывали", "Files you open will appear here")}</p>;

  const spot = (
    <>
      <div className="start-line">
        {field}
        {dock.searchButtons && !query && !kind && kinds().map(([id, title, Icon]) => (
          <button key={id} className="start-round start-isle" aria-label={title} title={title} onClick={() => { setKind(id); input.current?.focus(); }}><Icon size={18} /></button>
        ))}
      </div>
      {listed ? <section className="start-isle start-drop">{found}</section>
        : kind === "apps" ? <section className="start-isle start-drop">{everyApp}</section>
          : kind === "files" ? <section className="start-isle start-drop">{fileList}</section>
            : (
              <SearchOverview pins={dock.searchPins} recent={files} showRecent={dock.searchStrip}
                renderPin={(pin, index) => <PinTile look={tile} key={JSON.stringify([pin.target, index])} pin={pin} open={open} context={context} />}
                renderRecent={(f) => <Tile look={tile} key={f.path} name={f.name} app="" exe={f.path} onClick={() => open(f.path)} />} />
            )}
    </>
  );

  const power = (action: "lock" | "sleep" | "hibernate" | "shutdown" | "restart" | "signout") => () => {
    if (action === "lock" || action === "hibernate" || action === "sleep") hide();
    void (action === "sleep" ? call("sleep_computer") : call("power_action", { action, seconds: 0 })).catch(fail);
  };
  const start = (
    <>
      <div className={`start-isles${query || all ? " is-one" : ""}`} style={query || all ? undefined : {
        gridTemplateColumns: `minmax(0, 1fr)${dock.startAside || (dock.startHero && dock.startPlayer) ? " 262px" : ""}`,
        gridTemplateRows: `${dock.startHero || dock.startPlayer ? "150px " : ""}minmax(0, 1fr)`,
      }}>
        {query ? <section className="start-isle start-main">{found}</section> : all ? (
          <section className="start-isle start-main">
            <header><button className="start-chip" onClick={() => setAll(false)}><ArrowLeft size={14} />{dock.startFirst === "all" ? tr("Закреплённые", "Pinned") : tr("Назад", "Back")}</button><h2>{tr("Все программы", "All apps")}</h2></header>
            {everyApp}
          </section>
        ) : (
          <>
            {dock.startHero && <Hero whole={!dock.startPlayer} name={account?.name ?? ""} picture={wallpaper.picture} time={(now) => formatClock(now, settings.timeFormat, false)} />}
            {dock.startPlayer && <Now whole={!dock.startHero} active={shown} />}
            <section className="start-isle start-main" style={dock.startAside ? undefined : WHOLE}>
              <header><h2>{tr("Закреплённые", "Pinned")}</h2><button className="start-chip" onClick={() => setAll(true)}>{tr("Все программы", "All apps")}<ChevronRight size={14} /></button></header>
              <div className="start-scroll">
                {pins.length ? <div className="start-tiles">{pins.map((p, index) => <PinTile look={tile} key={JSON.stringify([p.target, index])} pin={p} open={open} context={context} />)}</div> : (
                  <button className="start-hint" onClick={() => setAll(true)}><LayoutGrid size={18} />{tr("Откройте «Все программы» и закрепите нужное правой кнопкой", "Open All apps and right-click an app to pin it")}</button>
                )}
                {fresh.length > 0 && (
                  <>
                    <h3>{tr("Недавно добавленные", "Recently added")}</h3>
                    <div className="start-tiles">{fresh.map((app) => <PinTile look={tile} key={app.target} pin={{ ...app, app: "", exe: "" }} open={open} context={context} />)}</div>
                  </>
                )}
              </div>
            </section>
            {dock.startAside && <section className="start-isle start-aside">
              <header><h2>{tr("Недавние", "Recent")}</h2>{files.length > 0 && <button className="start-clear" onClick={clear}>{tr("Очистить", "Clear")}</button>}</header>
              <div className="start-scroll">{dock.recent ? fileList : <p className="start-empty">{tr("Недавние файлы выключены в настройках", "Recent files are disabled in settings")}</p>}</div>
              <div className="start-folders">
                {account?.folders.map(([name, target]) => {
                  const [Icon, color, label] = FOLDERS[target] ?? [Folder, "#6d8fc9", () => name];
                  const folder = label();
                  return <button key={target} title={folder} aria-label={folder} style={{ background: color }} onClick={() => open(target)}><Icon size={17} /></button>;
                })}
              </div>
            </section>}
          </>
        )}
      </div>
      <div className="start-line">
        <button className="start-round start-isle" aria-label={tr("Учётная запись", "Account")} title={account?.name} aria-expanded={card === "account"} onClick={() => setCard("account")}>
          {account?.picture ? <img src={account.picture} alt="" /> : <UserRound size={20} />}
        </button>
        {field}
        <button className="start-round start-isle" aria-label={tr("Параметры Windows", "Windows settings")} title={tr("Параметры Windows", "Windows settings")} onClick={() => open("ms-settings:")}><Settings size={19} /></button>
        <button className="start-round start-isle" aria-label={tr("Питание", "Power")} title={tr("Питание", "Power")} aria-expanded={card === "power"} onClick={() => setCard("power")}><Power size={19} /></button>
      </div>
      {card && <div className="start-dim" onClick={() => setCard(null)} />}
      {card === "power" && (
        <section className="start-card is-power">
          <Round title={tr("Блокировка", "Lock")} color="#3b8ff2" icon={Lock} onClick={power("lock")} />
          <Round title={tr("Сон", "Sleep")} color="#6f6cf0" icon={Moon} onClick={power("sleep")} />
          {account?.hibernate && <Round title={tr("Гибернация", "Hibernate")} color="#a05cf0" icon={Clock3} onClick={power("hibernate")} />}
          <Round title={tr("Выключение", "Shut down")} color="#f0505a" icon={Power} onClick={power("shutdown")} />
          <Round title={tr("Перезагрузка", "Restart")} color="#f5a02a" icon={RotateCcw} onClick={power("restart")} />
        </section>
      )}
      {card === "account" && (
        <section className="start-card is-account">
          <header>{account?.picture ? <img src={account.picture} alt="" /> : <UserRound size={26} />}<b className="line">{account?.name}</b></header>
          <button onClick={() => open("ms-settings:yourinfo")}><UserRound size={16} />{tr("Моя учётная запись", "My account")}</button>
          <button onClick={() => { hide(); void openSettings("dock").catch(fail); }}><Settings2 size={16} />{tr("Настройки CorpaIs", "CorpaIs settings")}</button>
          <button onClick={power("lock")}><Lock size={16} />{tr("Заблокировать", "Lock")}</button>
          <button onClick={power("signout")}><LogOut size={16} />{tr("Выйти из Windows", "Sign out of Windows")}</button>
        </section>
      )}
    </>
  );

  const menuScope: PinScope = view;
  const menuPins = pinsOf(dock, menuScope);
  const place = menu ? pinIndex(menuPins, pinTarget(menu.app)) : -1;
  const canMove = view === "start" ? !all && !query : !listed && !kind;
  const shiftPin = (to: number) => {
    const operation = reorderPin(menuPins, place, to);
    if (operation) void updatePins(menuScope, operation).catch(fail);
  };
  const pinButton = (scope: PinScope, app: Found, add: string, remove: string) => {
    const there = hasPin(pinsOf(dock, scope), pinTarget(app));
    return <button onClick={() => pinAction(scope, app)}>{there ? <PinOff size={16} /> : <PinIcon size={16} />}{there ? remove : add}</button>;
  };
  const color = view === "search" ? dock.searchColor : dock.startColor;
  return (
    <div
      ref={root}
      className={`start-window is-${view} is-${dock.edge}${shown ? " is-shown" : ""}${dock.startPlain ? " is-plain" : ""}`}
      data-theme={color ? (isLight(color) ? "light" : "dark") : undefined}
      style={{
        "--glass": `${painted ? effectiveGlassOpacity(dock.opacity, true) : Math.max(dock.opacity, 80)}%`, "--cols": dock.startColumns, "--zoom": zoom,
        ...(color && { "--solid": color, "--bg": color }),
      } as CSSProperties}
      onKeyDown={onKeyDown}
      onContextMenu={(e) => e.preventDefault()}
      onPointerDown={(e) => {
        const at = e.target as Element;
        // Между плитками виден рабочий стол: щелчок туда закрывает.
        if (!at.closest(".start-isle, .start-menu, .start-card, .start-dim")) return hide();
        if (!at.closest(".start-menu")) setMenu(null);
      }}
    >
      {view === "search" ? spot : start}
      {error && <p className="start-error start-isle">{error}</p>}
      {menu && (
        <div ref={menuRef} className="start-menu" style={{ left: menu.x, top: menu.y }} onClick={() => setMenu(null)}>
          {pinButton("taskbar", menu.app, tr("Закрепить на панели задач", "Pin to taskbar"), tr("Убрать с панели задач", "Unpin from taskbar"))}
          {pinButton("start", menu.app, tr("Закрепить в Пуске", "Pin to Start"), tr("Убрать из Пуска", "Unpin from Start"))}
          {pinButton("search", menu.app, tr("Закрепить в Поиске", "Pin to Search"), tr("Убрать из Поиска", "Unpin from Search"))}
          {canMove && place >= 0 && (
            <span className="start-move">
              <button disabled={place === 0} onClick={() => shiftPin(place - 1)}><ChevronLeft size={16} />{tr("Левее", "Move left")}</button>
              <button disabled={place === menuPins.length - 1} onClick={() => shiftPin(place + 1)}>{tr("Правее", "Move right")}<ChevronRight size={16} /></button>
            </span>
          )}
          <button onClick={() => open(menu.app.target, true)}><ShieldAlert size={16} />{tr("Запустить от имени администратора", "Run as administrator")}</button>
        </div>
      )}
    </div>
  );
}

function Hero({ whole, name, picture, time }: { whole: boolean; name: string; picture: string; time: (now: Date) => string }) {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const timer = setInterval(() => setNow(new Date()), 5000);
    return () => clearInterval(timer);
  }, []);
  return (
    <section className="start-isle start-hero" style={{ ...(whole && WHOLE), ...(picture && { backgroundImage: `linear-gradient(90deg, #000a, #0003 70%), url("${picture}")` }) }}>
      <b>{greeting(now.getHours())}{name && `, ${name}`}</b>
      <strong>{time(now)}</strong>
      <span>{now.toLocaleDateString(locale(), { weekday: "long", day: "numeric", month: "long", year: "numeric" })}</span>
    </section>
  );
}

/** Что играет. Плеер спрашивается, только пока Пуск открыт. */
function Now({ whole, active }: { whole: boolean; active: boolean }) {
  const { track, refresh } = useTrack(2000, active);
  const [color, setColor] = useState("");
  const art = track?.art ?? "";
  useEffect(() => {
    let stale = false;
    setColor("");
    if (art) void coverColor(art).then((c) => !stale && setColor(c), () => {});
    return () => void (stale = true);
  }, [art]);
  const control = (action: "toggle" | "next" | "previous") => () => void call("media_control", { action }).then(() => setTimeout(() => void refresh(), 350), console.error);
  if (!track) return <section className="start-isle start-now is-quiet" style={whole ? WHOLE : undefined}><Music2 size={22} /><span>{tr("Сейчас ничего не играет", "Nothing playing")}</span></section>;
  return (
    <section className="start-isle start-now" style={{ ...(whole && WHOLE), "--tone": color || "var(--accent)", ...(art && { backgroundImage: `linear-gradient(#0003, #000c), url("${art}")` }) } as CSSProperties}>
      <b className="line">{track.title}</b>
      <span className="line">{track.artist}</span>
      <div>
        <button aria-label={tr("Предыдущий трек", "Previous track")} onClick={control("previous")}><SkipBack size={16} /></button>
        <button className="is-main" aria-label={track.playing ? tr("Пауза", "Pause") : tr("Играть", "Play")} onClick={control("toggle")}>{track.playing ? <Pause size={17} /> : <Play size={17} />}</button>
        <button aria-label={tr("Следующий трек", "Next track")} onClick={control("next")}><SkipForward size={16} /></button>
      </div>
    </section>
  );
}

type TileLook = { zoom: number; names: boolean };

function Tile({ name, app, exe, look, onClick, onContextMenu }: { name: string; app: string; exe: string; look: TileLook; onClick: () => void; onContextMenu?: (e: React.MouseEvent) => void }) {
  const [tone, setTone] = useState("");
  useEffect(() => {
    let stale = false;
    void toneOf(app, exe).then((t) => !stale && setTone(t));
    return () => void (stale = true);
  }, [app, exe]);
  return (
    <button className="start-app" title={name} onClick={onClick} onContextMenu={onContextMenu}>
      <span className="start-tile" style={tone ? ({ "--tone": tone } as CSSProperties) : undefined}><AppIcon app={app} exe={exe} size={Math.round(34 * look.zoom)} /></span>
      {look.names && <span className="start-name">{name}</span>}
    </button>
  );
}

function PinTile({ pin, look, open, context }: { pin: Pin; look: TileLook; open: (target: string) => void; context: (app: Found) => (e: React.MouseEvent) => void }) {
  const [app, exe] = pin.game_url ? [pin.app, pin.game_url] : pin.app || pin.exe ? [pin.app, pin.exe] : iconSource(pin.target);
  return <Tile look={look} name={pin.name} app={app} exe={exe} onClick={() => open(pinLaunch(pin))} onContextMenu={context(pin)} />;
}

const Round = ({ title, color, icon: Icon, onClick }: { title: string; color: string; icon: typeof Lock; onClick: () => void }) => (
  <button onClick={onClick}><span style={{ background: color }}><Icon size={24} /></span>{title}</button>
);

/** Программ сотни: значок спрашивается, только когда строка показалась. */
function LazyIcon({ target, game, size }: { target: string; game?: string; size: number }) {
  const place = useRef<HTMLSpanElement>(null);
  const [seen, setSeen] = useState(false);
  useEffect(() => {
    const watcher = new IntersectionObserver(([entry]) => entry.isIntersecting && setSeen(true), { rootMargin: "120px" });
    watcher.observe(place.current!);
    return () => watcher.disconnect();
  }, []);
  const [app, exe] = iconSource(target, game);
  return <span ref={place} className="start-lazy" style={{ width: size, height: size }}>{seen && <AppIcon app={app} exe={exe} size={size} />}</span>;
}
