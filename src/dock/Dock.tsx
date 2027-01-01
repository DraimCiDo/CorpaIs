import { locale, language, tr } from "../i18n";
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
import { pinLaunch, pinIndex, updatePins } from "./pins";
import { SoundPanel } from "./SoundPanel";
import { StartLogo } from "./StartLogo";
import { dockRegion, dockRects } from "./region";
import { barCenter } from "./startAnchor";
import { GlassShape, effectiveGlassOpacity, radiusOf, useGlass } from "../glass";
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
  const { settings } = useSettings();
  const dock = settings.dock;
  const [state, setState] = useState<DockState>(NOTHING);
  const [tray, setTray] = useState<TrayView[]>([]);
  const [popup, setPopup] = useState<Popup | null>(null);
  const [tip, setTip] = useState<{ text: string; x: number } | null>(null);
  const uiLanguage = language();
  useEffect(() => setTip(null), [uiLanguage]);
  const [hovered, setHovered] = useState(false);
  const [started, setStarted] = useState(false);
  const [failure, setFailure] = useState("");
  const [names, setNames] = useState(new Map<string, string>());
  const fail = useCallback((error: unknown) => setFailure(String(error)), []);

  // Tray gestures hold their source until release. Do not move/re-key its DOM
  // button under capture, or let a drag turn into a native application click.
  const trayPress = useRef<{
    pointer: number; source: HTMLButtonElement; id: string; key: string;
    origin: "shown" | "hidden"; x: number; y: number; moved: boolean;
  } | null>(null);
  const [trayPressing, setTrayPressing] = useState(false);
  const [trayDrag, setTrayDrag] = useState<{ id: string; over: "shown" | "hidden" | null; x: number; y: number } | null>(null);
  const watchRevision = useRef(0);
  const suppressTrayClick = useRef(false);
  const afterTrayDrag = useRef(false);
  const clickOffset = useRef(0);
  const finishTray = useCallback((cancel = false) => {
    const press = trayPress.current;
    trayPress.current = null;
    if (press) {
      if (press.moved || cancel) {
        suppressTrayClick.current = true;
        afterTrayDrag.current = true;
      }
      if (press.source.hasPointerCapture(press.pointer)) {
        press.source.releasePointerCapture(press.pointer);
      }
    }
    setTrayPressing(false);
    setTrayDrag(null);
  }, []);

  useEffect(() => {
    void call("dock_state").then((s) => s && setState(s));
    void call("all_apps").then((apps) => setNames(new Map(apps.map((a) => [a.target.replace(/^shell:AppsFolder\\/, "").toLowerCase(), a.name]))));
    const stops = [
      subscribe<DockState>("dock-state", setState),
      observe<TrayView[]>("dock-tray", () => call("dock_tray"), setTray),
      subscribe<boolean>("dock-start", setStarted),
      subscribe<number>("dock-close", (revision) => {
        if (revision !== watchRevision.current) return;
        finishTray(true); setPopup(null);
      }),
    ];
    return () => stops.forEach((stop) => stop());
  }, []);
  useEffect(() => {
    if (!failure) return;
    const timer = setTimeout(() => setFailure(""), 4500);
    return () => clearTimeout(timer);
  }, [failure]);

  // Порядок на время перетаскивания: сохраняется, когда кнопку отпустят.
  type Dragged = { pins: DockSettings["pins"]; at: number };
  const [dragged, setDragged] = useState<Dragged | null>(null);
  const draggedLatest = useRef<Dragged | null>(null);
  const previewDrag = (next: Dragged | null) => { draggedLatest.current = next; setDragged(next); };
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
  const hidden = covered && !hovered && !popup && !started && !calling && !failure && !dragged && !trayPressing;
  const [slidAway, setAway] = useState(false);
  const away = hidden && slidAway;
  useEffect(() => {
    if (!hidden) return setAway(false);
    const timer = setTimeout(() => setAway(true), SLIDE);
    return () => clearTimeout(timer);
  }, [hidden]);
  // Queue mode changes: don't let an earlier outside-watch request overwrite
  // the drag mode when the pointer crosses the transparent gap.
  const watch = useRef<Promise<unknown>>(Promise.resolve());
  useEffect(() => {
    const revision = ++watchRevision.current;
    watch.current = watch.current.catch(() => {}).then(() => call("dock_watch_outside", { on: popup !== null || trayPressing, dragging: trayPressing, revision }));
  }, [popup !== null, trayPressing]);
  useEffect(() => {
    const blur = () => { if (trayPress.current) finishTray(true); };
    window.addEventListener("blur", blur);
    return () => {
      window.removeEventListener("blur", blur);
      finishTray(true);
      watch.current = watch.current.catch(() => {}).then(() => call("dock_watch_outside", { on: false }));
    };
  }, [finishTray]);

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
  const inset = dock.size + dock.gap * (dock.shape === "island" ? 1 : 0) + 8;
  const startAnchor = useCallback(() => {
    const viewport = { width: window.innerWidth, height: window.innerHeight, scale: window.devicePixelRatio };
    return { x: barCenter(bar.current?.getBoundingClientRect() ?? null, viewport.width), inset, viewport };
  }, [inset]);
  const startQueue = useRef<Promise<unknown>>(Promise.resolve());
  const anchorKey = useRef("");
  const anchorRevision = useRef(0);
  const { requested, painted, putGlass } = useGlass(settings);
  // Выезжающая панель получает размытие, когда встанет на место.
  const [settled, setSettled] = useState(false);
  useEffect(() => {
    if (hidden || gone) return setSettled(false);
    const timer = setTimeout(() => setSettled(true), SLIDE);
    return () => clearTimeout(timer);
  }, [hidden, gone]);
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
    const shape = (el: HTMLElement): GlassShape => ({ ...layout(el), radius: radiusOf(el) });
    putGlass(requested && settled && !hidden && !gone ? [shape(bar.current), ...Array.from(root.current.querySelectorAll<HTMLElement>("[data-hit]"), shape)] : [], window.devicePixelRatio);
    region.update(rects, { width: window.innerWidth, height: window.innerHeight, scale: window.devicePixelRatio }, force);
    if (!started) {
      if (anchorKey.current) { anchorKey.current = ""; anchorRevision.current++; }
      return;
    }
    const anchor = startAnchor();
    const key = JSON.stringify([anchor, dock.startSize, dock.edge]);
    if (key !== anchorKey.current || force) {
      anchorKey.current = key;
      const revision = ++anchorRevision.current;
      // Coalesce resize and DPI events while a previous IPC move is outstanding.
      // Rust ignores this command for Search and for docks other than the opener.
      startQueue.current = startQueue.current.catch(() => {}).then(async () => {
        if (revision !== anchorRevision.current) return;
        try { await call("start_reposition", anchor); }
        catch (error) {
          if (revision === anchorRevision.current) anchorKey.current = "";
          console.error(error);
        }
      });
    }
  }, [region, putGlass, requested, settled, hidden, gone, away, hovered, festive, dock.zoom, dock.edge, dock.startSize, started, startAnchor]);
  const measureLatest = useRef(measure);
  measureLatest.current = measure;
  useLayoutEffect(() => measure());
  useEffect(() => () => { anchorRevision.current++; region.dispose(); }, [region]);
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

  const launch = (group: Group) => {
    const target = group.pin ? pinLaunch(group.pin) : group.app ? `shell:AppsFolder\\${group.app}` : group.exe;
    // A verified game alias is a client launch URI; its original Shell target
    // remains the identity/fallback rather than starting an arbitrary binary.
    const fallback = group.pin?.game_url ? group.pin.target !== target ? group.pin.target : "" : group.exe !== target ? group.exe : "";
    return void call("open_target", { target, admin: false })
      .catch(() => fallback ? call("open_target", { target: fallback, admin: false }) : Promise.reject(new Error(tr("Не удалось открыть", "Could not open"))))
      .catch(fail);
  };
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
    if (!group.windows.length || dragged || trayPress.current) return;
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

  const openStart = (view: "start" | "search") => {
    setPopup(null);
    setTip(null);
    const own = view === "start" ? dock.startOpens : dock.searchOpens;
    if (own === "windows") return void call("dock_system", { what: view }).catch(fail);
    call("start_toggle", { view, ...startAnchor() }).catch(fail);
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
  const press = useRef<{ x: number; at: number; target: string; moved: boolean } | null>(null);
  const dragPin = (e: PointerEvent<HTMLButtonElement>) => {
    const from = press.current;
    if (!from || !from.target) return;
    if (!from.moved && Math.abs(e.clientX - from.x) < 8) return;
    const list = draggedLatest.current?.pins ?? dock.pins;
    if (!from.moved) {
      from.at = pinIndex(list, from.target);
      if (from.at < 0) return;
      try { e.currentTarget.setPointerCapture(e.pointerId); } catch { return; }
      from.moved = true;
    }
    setTip(null);
    const step = e.currentTarget.offsetWidth;
    const to = Math.max(0, Math.min(list.length - 1, from.at + Math.round((e.clientX - from.x) / step)));
    if (to === from.at) {
      if (!draggedLatest.current) previewDrag({ pins: list, at: from.at });
      return;
    }
    from.x += (to - from.at) * step;
    previewDrag({ pins: move(list, from.at, to), at: to });
    from.at = to;
  };
  const drop = (e: PointerEvent<HTMLButtonElement>) => {
    if (e.button !== 0) return;
    const from = press.current, final = draggedLatest.current;
    if (from?.moved && final) {
      // Send a stable target + its next neighbor, not a stale full list.
      const before = final.pins[final.at + 1]?.target ?? null;
      void updatePins("taskbar", { kind: "move", target: from.target, before }).catch(fail);
    }
    previewDrag(null);
  };

  const trayHere = dock.tray === "all" || (dock.tray === "primary" && SCREEN === 0);
  const shownIcons = trayHere ? tray.filter((i) => isShown(i, dock.trayShown, dock.trayHidden)) : [];
  const moreIcons = trayHere ? tray.filter((i) => !isShown(i, dock.trayShown, dock.trayHidden)) : [];
  const overflow = useRef<HTMLButtonElement>(null);

  // The actual DOM under the pointer, not event.target (which is captured).
  const trayZone = (x: number, y: number): "shown" | "hidden" | null => {
    const element = document.elementFromPoint(x, y);
    const target = element?.closest<HTMLElement>("[data-tray-zone], .dock-popup.is-tray");
    return target && root.current?.contains(target) ? (target.dataset.trayZone ?? "hidden") as "shown" | "hidden" : null;
  };
  const stillPresent = (press: NonNullable<typeof trayPress.current>) => trayHere && !gone && !failure &&
    (press.origin === "shown" ? shownIcons : moreIcons).find((i) => i.id === press.id && i.key === press.key);
  useEffect(() => {
    if (trayPress.current && !stillPresent(trayPress.current)) finishTray(true);
  }, [tray, dock.trayShown, dock.trayHidden, trayHere, gone, failure, finishTray]);
  useEffect(() => {
    if (popup?.kind === "tray" && (!trayHere || (!moreIcons.length && !trayPressing))) setPopup(null);
  }, [popup?.kind, trayHere, moreIcons.length, trayPressing]);
  useLayoutEffect(() => {
    if (popup?.kind === "tray" && overflow.current) {
      const x = middleOf(overflow.current);
      if (Math.abs(x - popup.x) > .5) setPopup({ kind: "tray", x });
    }
  });

  const beginTray = (e: PointerEvent<HTMLButtonElement>, icon: TrayView, origin: "shown" | "hidden") => {
    if (e.button !== 0 || !e.isPrimary || trayPress.current) return;
    try {
      e.currentTarget.setPointerCapture(e.pointerId);
    } catch { return; }
    trayPress.current = { pointer: e.pointerId, source: e.currentTarget, id: icon.id, key: icon.key, origin, x: e.clientX, y: e.clientY, moved: false };
    setTrayPressing(true);
    clearTimeout(peeking.current);
  };
  const moveTray = (e: PointerEvent<HTMLButtonElement>) => {
    const press = trayPress.current;
    if (!press || press.pointer !== e.pointerId) return;
    if (!(e.buttons & 1) || !stillPresent(press)) return finishTray(true);
    if (!press.moved && Math.hypot(e.clientX - press.x, e.clientY - press.y) < 7) return;
    press.moved = true;
    suppressTrayClick.current = true;
    setTip(null);
    const over = trayZone(e.clientX, e.clientY);
    // Hovering over the chevron opens the overflow without generating a click.
    if (over === "hidden" && overflow.current && popup?.kind !== "tray") setPopup({ kind: "tray", x: middleOf(overflow.current) });
    setTrayDrag({ id: press.id, over, x: e.clientX, y: e.clientY });
  };
  const dropTray = (e: PointerEvent<HTMLButtonElement>) => {
    const press = trayPress.current;
    if (!press || press.pointer !== e.pointerId) return;
    const icon = stillPresent(press);
    const over = trayZone(e.clientX, e.clientY);
    const moved = press.moved || Math.hypot(e.clientX - press.x, e.clientY - press.y) >= 7;
    // Once captured, a release off the source is never treated as a click.
    const cancelled = !icon || moved || over !== press.origin;
    finishTray(cancelled);
    if (!press.moved || !icon || !icon.movable || !over || over === press.origin) return;
    void call("dock_tray_place", { id: icon.id, key: icon.key, shown: over === "shown" }).catch(fail);
  };
  const trayButton = (icon: TrayView, origin: "shown" | "hidden") => (
    <button
      key={icon.id}
      className={`dock-tray dock-tray-icon${trayDrag?.id === icon.id ? " is-dragged" : ""}`}
      aria-label={icon.tip}
      title={!icon.movable ? tr("Значок не имеет однозначного постоянного идентификатора", "The icon has no unique persistent identifier") : undefined}
      {...hint(icon.tip)}
      onPointerDown={(e) => beginTray(e, icon, origin)}
      onPointerMove={moveTray}
      onPointerUp={dropTray}
      onPointerCancel={() => finishTray(true)}
      onLostPointerCapture={(e) => { if (trayPress.current?.pointer === e.pointerId) finishTray(true); }}
      // Preserve the single-click / native double-click split. Chromium may
      // count a suppressed drag click in the same multi-click sequence.
      onClick={(e) => {
        setTip(null);
        if (e.detail === 0 || e.detail === 1) clickOffset.current = 0;
        if (afterTrayDrag.current) {
          clickOffset.current = Math.max(0, e.detail - 1);
          afterTrayDrag.current = false;
        }
        void call("dock_tray_click", { id: icon.id, kind: trayClickKind(e.detail - clickOffset.current) }).catch(fail);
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
      onPointerEnter: (e: PointerEvent) => !popup && !trayPress.current && text && setTip({ text, x: middleOf(e.currentTarget) }),
      onPointerLeave: () => setTip(null),
    };
  }
  const toggle = (next: Popup) => {
    setTip(null);
    setPopup((p) => (p?.kind === next.kind ? null : next));
  };

  const ghost = trayDrag && tray.find((icon) => icon.id === trayDrag.id);
  const compact = dock.size < 42;
  const style = {
    "--dock": `${dock.size}px`,
    "--zoom": dock.icon / 100,
    "--icon": `${Math.round(dock.size * 0.56 * (dock.icon / 100))}px`,
    "--gap": `${dock.shape === "island" ? dock.gap : 0}px`,
    "--glass": `${effectiveGlassOpacity(dock.opacity, painted)}%`,
    "--along": 0.5 + dock.offset / 100,
  } as CSSProperties;
  const opened = popup && "key" in popup ? groups.find((g) => g.key === popup.key) : undefined;

  // Ушедшая программа или последний скрытый значок не оставляют пустую карточку.
  // Пока значок переносят, пустая скрытая область нужна как цель.
  const emptyPopup = popup?.kind === "windows" ? !opened?.windows.length
    : popup?.kind === "app" ? !opened : popup?.kind === "tray" ? !moreIcons.length && !trayPressing : false;
  useLayoutEffect(() => {
    if (emptyPopup) setPopup((current) => current === popup ? null : current);
  }, [emptyPopup, popup]);

  return (
    <div
      ref={root}
      className={`dock-root is-${dock.shape} is-${dock.edge}${dock.width === "full" ? " is-full" : ""}${hidden ? " is-away" : ""}${dock.zoom ? " has-zoom" : ""}${compact ? " is-compact" : ""}${trayDrag ? " is-tray-dragging" : ""}`}
      style={style}
      onPointerDownCapture={(e) => {
        if (trayPress.current) {
          if (e.button !== 0) finishTray(true);
        } else suppressTrayClick.current = false;
      }}
      onClickCapture={(e) => {
        if (suppressTrayClick.current && e.detail !== 0) { e.preventDefault(); e.stopPropagation(); }
      }}
      onContextMenuCapture={(e) => {
        if (suppressTrayClick.current || trayPress.current?.moved) { e.preventDefault(); e.stopPropagation(); }
      }}
      onKeyDown={(e) => {
        if (e.key === "Escape" && trayPress.current) { finishTray(true); setPopup(null); }
      }}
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
            <button className="dock-button" data-open="start" aria-label={tr("Пуск", "Start")} aria-pressed={started} {...hint(tr("Пуск", "Start"))} onClick={() => openStart("start")}>
              <StartLogo look={dock.startLook} tint={dock.startTint} image={dock.startImage} size={Math.round((dock.size * 0.46 * dock.icon) / 100)} />
            </button>
          )}
          {dock.search && (
            <button className="dock-button" data-open="search" aria-label={tr("Поиск", "Search")} {...hint(tr("Поиск", "Search"))} onClick={() => openStart("search")}>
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
                    press.current = e.button === 0 ? { x: e.clientX, at: group.pin ? i : -1, target: group.pin?.target ?? "", moved: false } : null;
                  }}
                  onPointerMove={(e) => e.buttons === 1 && dragPin(e)}
                  onPointerUp={drop}
                  onPointerCancel={() => previewDrag(null)}
                  onLostPointerCapture={() => { if (draggedLatest.current) previewDrag(null); }}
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
                  <AppIcon app={group.app || (group.pin && !group.exe ? group.pin.target : "")} exe={group.pin?.game_url || group.exe} window={group.windows[0]?.id} size={Math.round(dock.size * 0.56 * (dock.icon / 100))} />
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
              {trayHere && (moreIcons.length > 0 || trayDrag || popup?.kind === "tray") && (
                <button ref={overflow} data-tray-zone="hidden" className={`dock-tray${trayDrag?.over === "hidden" ? " is-drop-target" : ""}`} aria-label={tr("Скрытые значки", "Hidden icons")} aria-expanded={popup?.kind === "tray"} {...hint(tr("Скрытые значки", "Hidden icons"))} onClick={(e) => toggle({ kind: "tray", x: middleOf(e.currentTarget) })}>
                  {dock.edge === "top" ? <ChevronDown size={15} /> : <ChevronUp size={15} />}
                </button>
              )}
              {trayHere && (shownIcons.length > 0 || trayDrag) && (
                <div data-tray-zone="shown" className={`dock-visible-tray${trayDrag?.over === "shown" ? " is-drop-target" : ""}${trayDrag ? " is-droppable" : ""}`}>
                  {shownIcons.map((icon) => trayButton(icon, "shown"))}
                </div>
              )}
            </>
          }
          open={(kind, x) => toggle({ kind, x })}
          onError={fail}
        />
        {dock.showDesktop && <button className="dock-desktop" aria-label={tr("Показать рабочий стол", "Show desktop")} {...hint(tr("Показать рабочий стол", "Show desktop"))} onClick={() => void call("dock_system", { what: "desktop" }).catch(fail)} />}
      </div>

      {trayDrag && ghost && <span className="dock-tray-ghost" aria-hidden="true" style={{ left: trayDrag.x, top: trayDrag.y }}>
        {ghost.picture ? <img src={ghost.picture} alt="" draggable={false} /> : <SquareActivity size={18} />}
      </span>}
      {(failure || tip) && !hidden && <Float x={failure ? window.innerWidth * (0.5 + dock.offset / 200) : tip!.x} className="dock-tip" placed={measure}>{failure || tip!.text}</Float>}
      {popup && !failure && !emptyPopup && (
        <Float key={popup.kind} x={popup.x} className={`dock-popup is-${popup.kind}`} placed={measure}>
          {popup.kind === "tray" && <div data-tray-zone="hidden" className={`dock-more${trayDrag?.over === "hidden" ? " is-drop-target" : ""}`}>
            {moreIcons.map((icon) => trayButton(icon, "hidden"))}
            {!moreIcons.length && <span className="dock-tray-empty">{tr("Перетащите значок сюда", "Drag an icon here")}</span>}
          </div>}
          {popup.kind === "clock" && <ClockPanel />}
          {popup.kind === "sound" && <SoundPanel onError={fail} />}
          {popup.kind === "bar" && (
            <>
              {item(<SquareActivity size={16} />, () => call("dock_system", { what: "taskmgr" }), tr("Диспетчер задач", "Task Manager"))}
              {item(<Settings2 size={16} />, () => openSettings("dock"), tr("Настройки панели", "Taskbar settings"))}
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
              {item(<AppIcon app={opened.app} exe={opened.pin?.game_url || opened.exe} window={opened.windows[0]?.id} size={18} />, () => launch(opened), nameOf(opened, names))}
              {opened.pin ? (
                item(<PinOff size={16} />, () => updatePins("taskbar", { kind: "remove", target: opened.pin!.target }), tr("Открепить", "Unpin"))
              ) : (
                item(<PinIcon size={16} />, () => pinGroup(opened), tr("Закрепить", "Pin"))
              )}
              {opened.windows.length > 0 && item(
                <X size={16} />,
                () => opened.windows.forEach((w) => void call("dock_window", { id: w.id, action: "close" })),
                opened.windows.length > 1 ? tr("Закрыть все окна", "Close all windows") : tr("Закрыть окно", "Close window"),
              )}
              {taskTargets(opened).length > 0 && (
                <button
                  className={`dock-item dock-end-task${popup.end ? " is-armed" : ""}`}
                  title={tr("Принудительно завершить процессы. Другие окна этих процессов могут закрыться, несохранённые данные — потеряться.", "Force-end these processes. Other windows may close and unsaved data may be lost.")}
                  onClick={() => {
                    if (!popup.end) {
                      setPopup({ ...popup, end: taskTargets(opened) });
                      return;
                    }
                    setPopup(null);
                    void call("dock_end_task", { targets: popup.end }).catch(fail);
                  }}
                >
                  <Skull size={16} /><span className="line">{popup.end ? tr("Завершить принудительно?", "Force end?") : tr("Убить задачу", "Kill task")}</span>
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
    if (!group.app && !group.exe) throw new Error(tr("Нет цели запуска", "No launch target"));
    return updatePins("taskbar", { kind: "add", pin: { name: nameOf(group, names), target: known || !group.exe ? `shell:AppsFolder\\${group.app}` : group.exe, app: group.app, exe: group.exe } });
  }

  function item(icon: ReactNode, run: () => unknown, text: string) {
    return (
      <button
        className="dock-item"
        onClick={() => {
          setPopup(null);
          void Promise.resolve().then(run).catch(fail);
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
        <button className="dock-tray" aria-label={tr("Микрофон выключен", "Microphone muted")} {...hint(tr("Микрофон выключен", "Microphone muted"))} onClick={() => void call("toggle_mic").catch(onError)}><MicOff size={15} /></button>
      )}
      {dock.layout && indicators?.layout && (
        <button className="dock-lang" aria-label={tr("Раскладка", "Keyboard layout")} {...hint(tr("Сменить раскладку", "Switch keyboard layout"))} onClick={() => void call("next_layout").catch(onError)}>{indicators.layout}</button>
      )}
      {dock.network && switches && (
        <button className="dock-tray" aria-label={tr("Сеть", "Network")} {...hint(switches.network || tr("Нет сети", "No network"))} onClick={() => void call("dock_system", { what: "network" }).catch(onError)}><Net size={16} /></button>
      )}
      {dock.sound && volume && (
        <button className="dock-tray" aria-label={tr("Звук", "Sound")} {...hint(volume.muted ? tr("Звук выключен", "Muted") : tr(`Громкость ${volume.level} %`, `Volume ${volume.level}%`))} onWheel={(e) => wheel(e.deltaY)} onClick={(e) => open("sound", middleOf(e.currentTarget))}><Sound size={16} /></button>
      )}
      {dock.battery && battery && (
        <span className="dock-battery" {...hint(battery.charging ? tr("Заряжается", "Charging") : tr("Батарея", "Battery"))}><Cell size={17} />{!compact && `${battery.percent}%`}</span>
      )}
      {dock.clock && (
        <button className="dock-clock" aria-label={tr("Часы и календарь", "Clock and calendar")} onClick={(e) => open("clock", middleOf(e.currentTarget))}>
          <b>{formatClock(now, format, false)}</b>
          <span>{now.toLocaleDateString(locale(), compact ? { day: "numeric", month: "short" } : { day: "2-digit", month: "2-digit", year: "numeric" })}</span>
        </button>
      )}
    </div>
  );
}
