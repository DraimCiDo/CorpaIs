// Своя панель задач: Пуск, поиск, программы, значки и часы.
import { CSSProperties, PointerEvent, ReactNode, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { BatteryCharging, BatteryMedium, ChevronDown, ChevronUp, EthernetPort, MicOff, Pin as PinIcon, PinOff, Search, Settings2, SquareActivity, Skull, Volume1, Volume2, VolumeX, Wifi, WifiOff, X } from "lucide-react";
import { formatClock } from "../behavior";
import { Battery, Indicators, Switches, TrayView, Volume, call, inTauri, subscribe } from "../bridge";
import { DockSettings, Settings, holidayNow, useSettings } from "../settings";
import { openSettings } from "../settingsPage";
import { usePoll } from "../usePoll";
import { observe } from "../startup";
import { AppIcon } from "./AppIcon";
import { ClockPanel } from "./ClockPanel";
import { DockHoliday } from "./DockHoliday";
import { WindowCards } from "./WindowCards";
import { Action, DockState, Group, TaskTarget, taskTargets, trayClickKind, clickAction, groupWindows, isShown, middleAction, move, nameOf, numberAction } from "./groups";
import { SoundPanel } from "./SoundPanel";
import { StartLogo } from "./StartLogo";
import { dockRegion, dockRects } from "./region";
import "./dock.css";

const SCREEN = inTauri ? Number(getCurrentWindow().label.slice(5)) || 0 : 0;
const NOTHING: DockState = { windows: [], covered: [], fullscreen: [] };
/** Пока панель уезжает, щелчки ещё её. */
const SLIDE = 220;

type Popup =
  | { kind: "app"; key: string; x: number; end?: TaskTarget[] }
  /** `hover` — открыт наведением и сам закроется. `at` — выбранное окно. */
  | { kind: "windows"; key: string; x: number; at: number; hover: boolean }
  | { kind: "tray" | "clock" | "sound" | "bar"; x: number };

const middleOf = (element: Element) => {
  const { left, width } = element.getBoundingClientRect();
  return left + width / 2;
};

export function Dock() {
  const { settings, save } = useSettings();
  const dock = settings.dock;
  const change = (next: Partial<DockSettings>) => void save({ dock: { ...dock, ...next } });
  const [state, setState] = useState<DockState>(NOTHING);
  const [tray, setTray] = useState<TrayView[]>([]);
  const [popup, setPopup] = useState<Popup | null>(null);
  const [tip, setTip] = useState<{ text: string; x: number } | null>(null);
  const [hovered, setHovered] = useState(false);
  const [started, setStarted] = useState(false);
  const [failure, setFailure] = useState("");
  const [names, setNames] = useState(new Map<string, string>());
  const fail = useCallback((error: unknown) => setFailure(String(error)), []);

  useEffect(() => {
    void call("dock_state").then((s) => s && setState(s));
    void call("all_apps").then((apps) => setNames(new Map(apps.map((a) => [a.target.replace(/^shell:AppsFolder\\/, "").toLowerCase(), a.name]))));
    const stops = [
      subscribe<DockState>("dock-state", setState),
      observe<TrayView[]>("dock-tray", () => call("dock_tray"), setTray),
      subscribe<boolean>("dock-start", setStarted),
      subscribe("dock-close", () => setPopup(null)),
    ];
    return () => stops.forEach((stop) => stop());
  }, []);
  useEffect(() => {
    if (!failure) return;
    const timer = setTimeout(() => setFailure(""), 4500);
    return () => clearTimeout(timer);
  }, [failure]);

  // Порядок на время перетаскивания: сохраняется, когда кнопку отпустят.
  const [dragged, setDragged] = useState<{ pins: DockSettings["pins"]; at: number } | null>(null);
  const pins = dragged?.pins ?? dock.pins;
  const windows = useMemo(
    () => (dock.ownWindows && dock.screens === "all" ? state.windows.filter((w) => w.screen === SCREEN) : state.windows),
    [state.windows, dock.ownWindows, dock.screens],
  );
  const groups = useMemo(() => groupWindows(pins, windows), [pins, windows]);

  // Прятаться ли: поверх игры — совсем, над развёрнутым окном — до прихода курсора.
  const gone = Boolean(state.fullscreen[SCREEN]);
  const calling = groups.some((g) => g.windows.some((w) => w.flashing));
  const covered = dock.autoHide === "always" || (dock.autoHide === "maximized" && state.covered[SCREEN]);
  const hidden = covered && !hovered && !popup && !started && !calling && !failure && !dragged;
  const [slidAway, setAway] = useState(false);
  const away = hidden && slidAway;
  useEffect(() => {
    if (!hidden) return setAway(false);
    const timer = setTimeout(() => setAway(true), SLIDE);
    return () => clearTimeout(timer);
  }, [hidden]);
  useEffect(() => void call("dock_watch_outside", { on: popup !== null }), [popup !== null]);

  // Курсор: без фокуса окно всё равно получает его движение внутри своей области.
  const leaving = useRef(0);
  const peeking = useRef(0);
  const enter = () => {
    clearTimeout(leaving.current);
    leaving.current = window.setTimeout(() => setHovered(true), hidden ? 90 : 0);
  };
  const leave = () => {
    clearTimeout(leaving.current);
    setTip(null);
    clearTimeout(peeking.current);
    leaving.current = window.setTimeout(() => {
      setHovered(false);
      setPopup((p) => (p?.kind === "windows" && p.hover ? null : p));
    }, 450);
  };

  const festive = settings.holidayPlace !== "island" && holidayNow(settings, new Date());
  // Область, где окно принимает мышь: панель, открытый список и подсказка.
  const root = useRef<HTMLDivElement>(null);
  const bar = useRef<HTMLDivElement>(null);
  const [region] = useState(() => dockRegion((rects, viewport) => call("dock_region", { rects, viewport }), console.error));
  const measure = useCallback((force = false) => {
    if (!root.current || !bar.current) return;
    // По горизонтали учитываем CSS translate и дробные координаты. По высоте
    // берём положение в вёрстке, а не промежуточный кадр анимации.
    const layout = (el: HTMLElement) => {
      const area = el.getBoundingClientRect();
      return { x: area.left, y: el.offsetTop, width: area.width, height: area.height };
    };
    const side = festive ? 10 : 6;
    const rects = dockRects(layout(bar.current),
      Array.from(root.current.querySelectorAll<HTMLElement>("[data-hit]"), layout),
      window.innerHeight, dock.edge === "top", away, side, hovered && dock.zoom ? 22 : side);
    region.update(rects, { width: window.innerWidth, height: window.innerHeight, scale: window.devicePixelRatio }, force);
  }, [region, away, hovered, festive, dock.zoom, dock.edge]);
  const measureLatest = useRef(measure);
  measureLatest.current = measure;
  useLayoutEffect(() => measure());
  useEffect(() => () => region.dispose(), [region]);
  useEffect(() => {
    const remeasure = () => measureLatest.current();
    const watcher = new ResizeObserver(remeasure);
    watcher.observe(bar.current!);
    watcher.observe(root.current!);
    window.addEventListener("resize", remeasure);
    // DPI может смениться при той же ширине и высоте страницы.
    let resolution: MediaQueryList;
    const watchScale = () => {
      resolution?.removeEventListener("change", watchScale);
      resolution = matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
      resolution.addEventListener("change", watchScale);
      remeasure();
    };
    watchScale();
    const stop = subscribe("dock-geometry", () => measureLatest.current(true));
    return () => {
      watcher.disconnect();
      window.removeEventListener("resize", remeasure);
      resolution?.removeEventListener("change", watchScale);
      stop();
    };
  }, []);
  useEffect(() => {
    // Возвращая окно после полноэкранного режима, обновляем и вырез.
    let stale = false;
    void call("set_window_visible", { on: !gone }).then(() => {
      if (!gone && !stale) measureLatest.current(true);
    }).catch(console.error);
    return () => { stale = true; };
  }, [gone]);

  const launch = (group: Group) =>
    void call("open_target", { target: group.pin?.target ?? (group.app ? `shell:AppsFolder\\${group.app}` : group.exe), admin: false })
      .catch(() => group.exe ? call("open_target", { target: group.exe, admin: false }) : Promise.reject(new Error("Не удалось открыть")))
      .catch(fail);
  const chooser = (group: Group, x: number, hover = false): Popup =>
    ({ kind: "windows", key: group.key, x, hover, at: Math.max(0, group.windows.findIndex((w) => w.active)) });
  /** Колесо над программой или её окнами выбирает окно, нажатие колеса его открывает. */
  const rolled = useRef(0);
  const roll = (group: Group, delta: number, x: number) => {
    if (!group.windows.length) return;
    rolled.current += delta;
    if (Math.abs(rolled.current) < 60) return;
    const by = Math.sign(rolled.current);
    rolled.current = 0;
    clearTimeout(peeking.current);
    setTip(null);
    setPopup((p) => (p?.kind === "windows" && p.key === group.key ? { ...p, at: (p.at + by + group.windows.length) % group.windows.length } : group.windows.length > 1 ? chooser(group, x) : p));
  };
  const peek = (group: Group, element: Element) => {
    clearTimeout(peeking.current);
    if (!group.windows.length || dragged) return;
    const x = middleOf(element);
    // Открытое наведением переходит к соседней программе сразу.
    if (popup?.kind === "windows" && popup.hover) return setPopup(chooser(group, x, true));
    if (!dock.groupHover || popup) return;
    peeking.current = window.setTimeout(() => {
      setTip(null);
      setPopup((p) => p ?? chooser(group, x, true));
    }, 380);
  };
  const act = (group: Group, action: Action, x: number) => {
    clearTimeout(peeking.current);
    setTip(null);
    if (action.do === "launch") {
      setPopup(null);
      launch(group);
    } else if (action.do === "choose") {
      setPopup((p) => (p?.kind === "windows" && p.key === group.key && !p.hover ? null : chooser(group, x)));
    } else {
      setPopup(null);
      void call("dock_window", { id: action.id, action: action.do });
    }
  };

  const inset = dock.size + dock.gap * (dock.shape === "island" ? 1 : 0) + 8;
  const openStart = (view: "start" | "search") => {
    setPopup(null);
    setTip(null);
    const own = view === "start" ? dock.startOpens : dock.searchOpens;
    if (own === "windows") return void call("dock_system", { what: view }).catch(fail);
    const button = root.current?.querySelector(`[data-open=${view}]`) ?? bar.current!;
    call("start_toggle", { view, x: middleOf(button), inset }).catch(fail);
  };
  const latest = useRef({ groups, openStart, act });
  latest.current = { groups, openStart, act };
  useEffect(
    () =>
      subscribe<string>("dock-key", (key) => {
        // Панелей может быть несколько, отвечает одна.
        if (SCREEN !== 0) return;
        const { groups, openStart, act } = latest.current;
        if (key === "start" || key === "search") return openStart(key);
        const group = groups[Number(key.split(":")[1])];
        if (group) act(group, numberAction(group), window.innerWidth / 2);
      }),
    [],
  );

  // Перетаскивание закреплённых. Отпускание без сдвига — обычный щелчок.
  const press = useRef<{ x: number; at: number; moved: boolean } | null>(null);
  const dragPin = (e: PointerEvent<HTMLButtonElement>) => {
    const from = press.current;
    if (!from || from.at < 0) return;
    if (!from.moved && Math.abs(e.clientX - from.x) < 8) return;
    if (!from.moved) e.currentTarget.setPointerCapture(e.pointerId);
    from.moved = true;
    setTip(null);
    const step = e.currentTarget.offsetWidth;
    const to = Math.max(0, Math.min(pins.length - 1, from.at + Math.round((e.clientX - from.x) / step)));
    if (to === from.at) return void (dragged ?? setDragged({ pins, at: from.at }));
    from.x += (to - from.at) * step;
    setDragged({ pins: move(pins, from.at, to), at: to });
    from.at = to;
  };
  const drop = () => {
    if (press.current?.moved && dragged) change({ pins: dragged.pins });
    setDragged(null);
  };

  const trayHere = dock.tray === "all" || (dock.tray === "primary" && SCREEN === 0);
  const shownIcons = trayHere ? tray.filter((i) => isShown(i, dock.trayShown, dock.trayHidden)) : [];
  const moreIcons = trayHere ? tray.filter((i) => !isShown(i, dock.trayShown, dock.trayHidden)) : [];
  const trayButton = (icon: TrayView) => (
    <button
      key={icon.id}
      className="dock-tray"
      aria-label={icon.tip}
      {...hint(icon.tip)}
      // Chromium emits two click events and then dblclick. The second click
      // is the native double-click part, not an additional complete left click.
      onClick={(e) => {
        setTip(null);
        void call("dock_tray_click", { id: icon.id, kind: trayClickKind(e.detail) }).catch(fail);
      }}
      onContextMenu={(e) => {
        e.preventDefault();
        e.stopPropagation();
        setTip(null);
        setPopup((p) => p?.kind === "tray" ? null : p);
        void call("dock_tray_click", { id: icon.id, kind: "right" }).catch(fail);
      }}
    >
      {icon.picture ? <img src={icon.picture} alt="" draggable={false} /> : <SquareActivity size={15} />}
    </button>
  );

  function hint(text: string) {
    return {
      onPointerEnter: (e: PointerEvent) => !popup && text && setTip({ text, x: middleOf(e.currentTarget) }),
      onPointerLeave: () => setTip(null),
    };
  }
  const toggle = (next: Popup) => {
    setTip(null);
    setPopup((p) => (p?.kind === next.kind ? null : next));
  };

  const compact = dock.size < 42;
  const style = {
    "--dock": `${dock.size}px`,
    "--zoom": dock.icon / 100,
    "--icon": `${Math.round(dock.size * 0.56 * (dock.icon / 100))}px`,
    "--gap": `${dock.shape === "island" ? dock.gap : 0}px`,
    "--glass": `${dock.opacity}%`,
    "--along": 0.5 + dock.offset / 100,
  } as CSSProperties;
  const opened = popup && "key" in popup ? groups.find((g) => g.key === popup.key) : undefined;

  // Ушедшая программа или последний скрытый значок не оставляют пустую карточку.
  const emptyPopup = popup?.kind === "windows" ? !opened?.windows.length
    : popup?.kind === "app" ? !opened : popup?.kind === "tray" ? !moreIcons.length : false;
  useLayoutEffect(() => {
    if (emptyPopup) setPopup((current) => current === popup ? null : current);
  }, [emptyPopup, popup]);

  return (
    <div
      ref={root}
      className={`dock-root is-${dock.shape} is-${dock.edge}${dock.width === "full" ? " is-full" : ""}${hidden ? " is-away" : ""}${dock.zoom ? " has-zoom" : ""}${compact ? " is-compact" : ""}`}
      style={style}
      onPointerEnter={enter}
      onPointerLeave={leave}
      onContextMenu={(e) => e.preventDefault()}
    >
      <div
        ref={bar}
        className="dock-bar"
        onContextMenu={(e) => {
          e.preventDefault();
          toggle({ kind: "bar", x: e.clientX });
        }}
      >
        {festive && !away && !gone && <DockHoliday dock={dock} settings={settings} />}
        <div className="dock-apps">
          {dock.start && (
            <button className="dock-button" data-open="start" aria-label="Пуск" aria-pressed={started} {...hint("Пуск")} onClick={() => openStart("start")}>
              <StartLogo look={dock.startLook} tint={dock.startTint} image={dock.startImage} size={Math.round((dock.size * 0.46 * dock.icon) / 100)} />
            </button>
          )}
          {dock.search && (
            <button className="dock-button" data-open="search" aria-label="Поиск" {...hint("Поиск")} onClick={() => openStart("search")}>
              <Search size={Math.round((dock.size * 0.4 * dock.icon) / 100)} color={dock.searchTint || undefined} />
            </button>
          )}
          {(dock.start || dock.search) && groups.length > 0 && <i className="dock-line" />}
          {groups.map((group, i) => {
            const name = nameOf(group, names);
            const active = group.windows.some((w) => w.active && !w.minimized);
            const flashing = group.windows.some((w) => w.flashing);
            const newcomer = !group.pin && groups[i - 1]?.pin;
            return (
              <span key={group.key} className="dock-slot">
                {newcomer && <i className="dock-line" />}
                <button
                  className={`dock-button dock-app${active ? " is-active" : ""}${flashing ? " is-calling" : ""}${dragged && dragged.at === i ? " is-dragged" : ""}`}
                  aria-label={name}
                  onPointerEnter={(e) => {
                    hint(group.windows.length === 1 ? group.windows[0].title || name : name).onPointerEnter(e);
                    peek(group, e.currentTarget);
                  }}
                  onPointerLeave={() => {
                    setTip(null);
                    clearTimeout(peeking.current);
                  }}
                  onWheel={(e) => roll(group, e.deltaY || e.deltaX, middleOf(e.currentTarget))}
                  onPointerDown={(e) => {
                    press.current = e.button === 0 ? { x: e.clientX, at: group.pin ? i : -1, moved: false } : null;
                  }}
                  onPointerMove={(e) => e.buttons === 1 && dragPin(e)}
                  onPointerUp={drop}
                  onPointerCancel={() => setDragged(null)}
                  onClick={(e) => {
                    if (press.current?.moved) return;
                    act(group, e.shiftKey ? { do: "launch" } : clickAction(group), middleOf(e.currentTarget));
                  }}
                  onAuxClick={(e) => {
                    if (e.button !== 1) return;
                    const chosen = popup?.kind === "windows" && popup.key === group.key ? group.windows[popup.at] : undefined;
                    act(group, chosen ? { do: "activate", id: chosen.id } : middleAction(group, dock.middleCloses), middleOf(e.currentTarget));
                  }}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    setTip(null);
                    setPopup({ kind: "app", key: group.key, x: middleOf(e.currentTarget) });
                  }}
                >
                  <AppIcon app={group.app || (group.pin && !group.exe ? group.pin.target : "")} exe={group.exe} window={group.windows[0]?.id} size={Math.round(dock.size * 0.56 * (dock.icon / 100))} />
                  {group.windows.length > 0 && <span className="dock-marks">{group.windows.slice(0, 3).map((w) => <i key={w.id} />)}</span>}
                </button>
              </span>
            );
          })}
        </div>
        <Status
          dock={dock}
          format={settings.timeFormat}
          compact={compact}
          hidden={away || gone}
          hint={hint}
          icons={
            <>
              {moreIcons.length > 0 && (
                <button className="dock-tray" aria-label="Скрытые значки" aria-expanded={popup?.kind === "tray"} {...hint("Скрытые значки")} onClick={(e) => toggle({ kind: "tray", x: middleOf(e.currentTarget) })}>
                  {dock.edge === "top" ? <ChevronDown size={15} /> : <ChevronUp size={15} />}
                </button>
              )}
              {shownIcons.map(trayButton)}
            </>
          }
          open={(kind, x) => toggle({ kind, x })}
          onError={fail}
        />
        {dock.showDesktop && <button className="dock-desktop" aria-label="Показать рабочий стол" {...hint("Показать рабочий стол")} onClick={() => void call("dock_system", { what: "desktop" }).catch(fail)} />}
      </div>

      {(failure || tip) && !hidden && <Float x={failure ? window.innerWidth * (0.5 + dock.offset / 200) : tip!.x} className="dock-tip" placed={measure}>{failure || tip!.text}</Float>}
      {popup && !failure && !emptyPopup && (
        <Float key={popup.kind} x={popup.x} className={`dock-popup is-${popup.kind}`} placed={measure}>
          {popup.kind === "tray" && <div className="dock-more">{moreIcons.map(trayButton)}</div>}
          {popup.kind === "clock" && <ClockPanel />}
          {popup.kind === "sound" && <SoundPanel onError={fail} />}
          {popup.kind === "bar" && (
            <>
              {item(<SquareActivity size={16} />, () => call("dock_system", { what: "taskmgr" }), "Диспетчер задач")}
              {item(<Settings2 size={16} />, () => openSettings("dock"), "Настройки панели")}
            </>
          )}
          {opened && popup.kind === "windows" && (
            <div
              onWheel={(e) => roll(opened, e.deltaY || e.deltaX, popup.x)}
              // Иначе нажатие колеса включило бы прокрутку браузера.
              onMouseDown={(e) => e.button === 1 && e.preventDefault()}
              onAuxClick={(e) => e.button === 1 && opened.windows[popup.at] && act(opened, { do: "activate", id: opened.windows[popup.at].id }, popup.x)}
            >
              <WindowCards look={dock.groupLook} windows={opened.windows} app={opened.app} exe={opened.exe} name={nameOf(opened, names)}
                at={popup.at} setAt={(at) => setPopup({ ...popup, at })} open={(id) => act(opened, { do: "activate", id }, popup.x)} />
            </div>
          )}
          {opened && popup.kind === "app" && (
            <>
              {item(<AppIcon app={opened.app} exe={opened.exe} window={opened.windows[0]?.id} size={18} />, () => launch(opened), nameOf(opened, names))}
              {opened.pin ? (
                item(<PinOff size={16} />, () => change({ pins: dock.pins.filter((p) => p !== opened.pin) }), "Открепить")
              ) : (
                item(<PinIcon size={16} />, () => pinGroup(opened), "Закрепить")
              )}
              {opened.windows.length > 0 && item(
                <X size={16} />,
                () => opened.windows.forEach((w) => void call("dock_window", { id: w.id, action: "close" })),
                opened.windows.length > 1 ? "Закрыть все окна" : "Закрыть окно",
              )}
              {taskTargets(opened).length > 0 && (
                <button
                  className={`dock-item dock-end-task${popup.end ? " is-armed" : ""}`}
                  title="Принудительно завершить процессы. Другие окна этих процессов могут закрыться, несохранённые данные — потеряться."
                  onClick={() => {
                    if (!popup.end) {
                      setPopup({ ...popup, end: taskTargets(opened) });
                      return;
                    }
                    setPopup(null);
                    void call("dock_end_task", { targets: popup.end }).catch(fail);
                  }}
                >
                  <Skull size={16} /><span className="line">{popup.end ? "Завершить принудительно?" : "Убить задачу"}</span>
                </button>
              )}
            </>
          )}
        </Float>
      )}
    </div>
  );

  function pinGroup(group: Group) {
    const known = group.app && names.has(group.app.toLowerCase());
    change({ pins: [...dock.pins, { name: nameOf(group, names), target: known || !group.exe ? `shell:AppsFolder\\${group.app}` : group.exe, app: group.app, exe: group.exe }] });
  }

  function item(icon: ReactNode, run: () => unknown, text: string) {
    return (
      <button
        className="dock-item"
        onClick={() => {
          setPopup(null);
          void Promise.resolve(run()).catch(fail);
        }}
      >
        {icon}<span className="line">{text}</span>
      </button>
    );
  }
}

/** Карточка над панелью: у края экрана сдвигается, чтобы поместиться. */
function Float({ x, className, placed, children }: { x: number; className: string; placed: () => void; children: ReactNode }) {
  const card = useRef<HTMLDivElement>(null);
  const [left, setLeft] = useState(x);
  const place = () => {
    if (!card.current) return;
    const half = card.current.getBoundingClientRect().width / 2 + 8;
    setLeft(Math.round(Math.max(half, Math.min(window.innerWidth - half, x))));
  };
  const latest = useRef({ place, placed });
  latest.current = { place, placed };
  useLayoutEffect(place);
  // Вырез окна идёт следом за карточкой, иначе её край срежет.
  useLayoutEffect(placed, [left, placed]);
  useEffect(() => {
    const watcher = new ResizeObserver(() => {
      latest.current.place();
      latest.current.placed();
    });
    watcher.observe(card.current!);
    // Если меняется ширина окна, край карточки может сдвинуться при том же размере.
    const resize = () => latest.current.place();
    window.addEventListener("resize", resize);
    return () => {
      watcher.disconnect();
      window.removeEventListener("resize", resize);
    };
  }, []);
  return <div ref={card} data-hit className={className} style={{ left }}>{children}</div>;
}

function Status({ dock, format, compact, hidden, icons, hint, open, onError }: {
  dock: DockSettings;
  format: Settings["timeFormat"];
  compact: boolean;
  hidden: boolean;
  icons: ReactNode;
  hint: (text: string) => object;
  open: (kind: "clock" | "sound", x: number) => void;
  onError: (error: unknown) => void;
}) {
  const [indicators, setIndicators] = useState<Indicators | null>(null);
  const [switches, setSwitches] = useState<Switches | null>(null);
  const [volume, setVolume] = useState<Volume | null>(null);
  const [battery, setBattery] = useState<Battery | null>(null);
  const [now, setNow] = useState(new Date());
  useEffect(() => {
    void call("indicators").then(setIndicators);
    const stops = [subscribe<Indicators>("indicators", setIndicators), subscribe<Volume>("volume-key", setVolume)];
    return () => stops.forEach((stop) => stop());
  }, []);
  // Пока панель спрятана, спрашивать нечего.
  usePoll(async () => setSwitches(await call("switches")), 15_000, dock.network && !hidden);
  usePoll(async () => setVolume(await call("volume")), 2_000, dock.sound && !hidden);
  usePoll(async () => setBattery(await call("battery")), 30_000, dock.battery && !hidden);
  useEffect(() => {
    if (hidden) return;
    setNow(new Date());
    let timer = 0;
    const next = () => {
      timer = window.setTimeout(() => {
        setNow(new Date());
        next();
      }, 60_050 - (Date.now() % 60_000));
    };
    next();
    return () => clearTimeout(timer);
  }, [hidden]);

  const wheel = (delta: number) => {
    if (!volume) return;
    const level = Math.max(0, Math.min(100, volume.level + (delta < 0 ? 2 : -2)));
    setVolume({ ...volume, level, muted: false });
    void call("set_volume", { level, muted: false }).catch(onError);
  };
  const Sound = !volume || volume.muted || volume.level === 0 ? VolumeX : volume.level < 50 ? Volume1 : Volume2;
  const Net = !switches?.network ? WifiOff : switches.wifi ? Wifi : EthernetPort;
  const Cell = battery?.charging ? BatteryCharging : BatteryMedium;

  return (
    <div className="dock-status">
      <i className="dock-line" />
      {icons}
      {indicators?.muted && (
        <button className="dock-tray" aria-label="Микрофон выключен" {...hint("Микрофон выключен")} onClick={() => void call("toggle_mic").catch(onError)}><MicOff size={15} /></button>
      )}
      {dock.layout && indicators?.layout && (
        <button className="dock-lang" aria-label="Раскладка" {...hint("Сменить раскладку")} onClick={() => void call("next_layout").catch(onError)}>{indicators.layout}</button>
      )}
      {dock.network && switches && (
        <button className="dock-tray" aria-label="Сеть" {...hint(switches.network || "Нет сети")} onClick={() => void call("dock_system", { what: "network" }).catch(onError)}><Net size={16} /></button>
      )}
      {dock.sound && volume && (
        <button className="dock-tray" aria-label="Звук" {...hint(volume.muted ? "Звук выключен" : `Громкость ${volume.level} %`)} onWheel={(e) => wheel(e.deltaY)} onClick={(e) => open("sound", middleOf(e.currentTarget))}><Sound size={16} /></button>
      )}
      {dock.battery && battery && (
        <span className="dock-battery" {...hint(battery.charging ? "Заряжается" : "Батарея")}><Cell size={17} />{!compact && `${battery.percent}%`}</span>
      )}
      {dock.clock && (
        <button className="dock-clock" aria-label="Часы и календарь" onClick={(e) => open("clock", middleOf(e.currentTarget))}>
          <b>{formatClock(now, format, false)}</b>
          <span>{now.toLocaleDateString("ru-RU", compact ? { day: "numeric", month: "short" } : { day: "2-digit", month: "2-digit", year: "numeric" })}</span>
        </button>
      )}
    </div>
  );
}
