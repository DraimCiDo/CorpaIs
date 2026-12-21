import { CSSProperties, lazy, Suspense, useCallback, useEffect, useRef, useState } from "react";
import { usePoll } from "./usePoll";
import { coverColor, normalize, wavePath } from "./wave";
import {
  AudioLines,
  ClipboardList,
  CloudSun,
  House,
  Inbox,
  MessageCircle,
  NotebookPen,
  Pin,
  Settings2,
  TriangleAlert,
  SlidersHorizontal,
  Type,
} from "lucide-react";
import { Battery, Cursor, Rect, call, onCommand, onCursor, onFileDrag, onToggle, subscribe } from "./bridge";
import { Card } from "./Card";
import { CommandBar } from "./CommandBar";
import { send, useBusy } from "./ai";
import { Character, Mood, characterSize, characterSpace, hasBody } from "./Character";
import { Holiday } from "./Holiday";
import { holidayNow, useSettings } from "./settings";
import { useLive } from "./live";
import { Front, NOTHING_IN_FRONT, canReveal, hideReason } from "./behavior";
import { useTrack } from "./useTrack";
import { useObs } from "./obs";
import { MUSIC_WIDTH } from "./MusicPill";
import { RecordStrip } from "./RecordStrip";
import { ReplayEditor } from "./ReplayEditor";
import { isDraggingOut } from "./drag";
import { Weather } from "./tabs/Weather";
import { useRecorders } from "./useRecorders";
import { precipitationSoon, temperature, useForecast } from "./weather";
import { NoticeCard } from "./NoticeCard";
import { Controls } from "./tabs/Controls";
import { Pill } from "./Pill";
import { tick } from "./schedule";
import { CAPSULE_GAP, islandPath } from "./shape";
import { useStore } from "./store";
import { addToShelf, scheduleStore, shelfStore } from "./stores";
import { Clipboard } from "./tabs/Clipboard";
import { Home } from "./tabs/Home";
import { Shelf } from "./tabs/Shelf";
import { isTyping, stopTyping } from "./typing";
import { setSource } from "./sites";
import { fileName, linux } from "./platform";

const Chat = lazy(() => import("./tabs/Chat").then((m) => ({ default: m.Chat })));
const Note = lazy(() => import("./tabs/Note").then((m) => ({ default: m.Note })));
const TextTools = lazy(() => import("./tabs/TextTools").then((m) => ({ default: m.TextTools })));

/** Должно совпадать с шириной окна в tauri.conf.json. */
const WINDOW_WIDTH = 760;
const CENTER = WINDOW_WIDTH / 2;

type View = "closed" | "open" | "card" | "command" | "strip" | "chip" | "level" | "error" | "replay";
type Size = { width: number; height: number; radius: number };

const SIZES: Record<View, Size> = {
  closed: { width: 250, height: 38, radius: 18 },
  open: { width: 680, height: 420, radius: 34 },
  card: { width: 460, height: 78, radius: 28 },
  command: { width: 600, height: 400, radius: 30 },
  strip: { width: 340, height: 42, radius: 20 },
  chip: { width: 108, height: 38, radius: 18 },
  level: { width: 280, height: 44, radius: 22 },
  error: { width: 440, height: 66, radius: 26 },
  replay: { width: 560, height: 170, radius: 28 },
};

const TABS = [
  { id: "home", label: "Главная", icon: House },
  { id: "clipboard", label: "Буфер", icon: ClipboardList },
  { id: "shelf", label: "Полка", icon: Inbox },
  { id: "text", label: "Текст", icon: Type },
  { id: "chat", label: "Чат", icon: MessageCircle },
  { id: "note", label: "Заметка", icon: NotebookPen },
  { id: "weather", label: "Погода", icon: CloudSun },
  { id: "controls", label: "Управление", icon: SlidersHorizontal },
] as const;

type TabId = (typeof TABS)[number]["id"];

/** Спрятан ли остров из-за программы на весь экран: тогда звук слушать незачем. */
const hidden0 = (s: { hideFullscreen: boolean }, front: Front) => s.hideFullscreen && front.fullscreen;

function hitRect(size: Size, margin: number): Rect {
  // Запас по краям, чтобы остров не закрывался от дрожания руки на границе.
  return {
    x: CENTER - size.width / 2 - margin,
    y: 0,
    width: size.width + margin * 2,
    height: size.height + margin,
  };
}

const contains = (r: Rect, c: Cursor) =>
  c.x >= r.x && c.x <= r.x + r.width && c.y >= r.y - 1 && c.y <= r.y + r.height;

function cursorPull(c: Cursor, size: Size, liquid: boolean) {
  return liquid && Math.abs(c.x - CENTER) < size.width / 2
    ? Math.max(0, 9 - Math.abs(c.y - size.height) / 8)
    : 0;
}

export function Island() {
  const [open, setOpen] = useState(false);
  const [command, setCommand] = useState(false);
  const [pinned, setPinned] = useState(false);
  const [tab, setTab] = useState<TabId>("home");
  const [textVisited, setTextVisited] = useState(false);
  const [error, setError] = useState("");
  const [spoken, setSpoken] = useState("");
  const [trimming, setTrimming] = useState("");
  const schedule = useStore(scheduleStore);
  const shelved = useStore(shelfStore).length;

  const { settings, save } = useSettings();
  const live = useLive(setError, settings);
  const obs = useObs(settings.obs, settings.obsPort, settings.obsPassword);
  const latestSettings = useRef({ settings, save });
  latestSettings.current = { settings, save };
  const [revealed, setRevealed] = useState(false);
  const [front, setFront] = useState<Front>(NOTHING_IN_FRONT);
  const { track } = useTrack(2000);
  const [look, setLook] = useState({ x: 0, y: 0 });
  const [asleep, setAsleep] = useState(false);
  const alert = schedule.alerts[0];
  const recorders = useRecorders({
    onError: setError,
    // Сказанное голосом открывает командную строку с этим текстом.
    onCommandText: (text) => {
      setSpoken(text.replace(/[.!?]+$/, ""));
      setOpen(false);
      setCommand(true);
    },
    onText: (text) => live.show({ kind: "voice", title: text, note: "Надиктовано · в буфере", value: text, time: 10_000 }),
    onVideo: (path) => live.show({ kind: "video", title: "Запись готова", note: fileName(path), value: path, time: 10_000 }),
  });
  const { forecast } = useForecast();
  const recording = recorders.voice !== null || recorders.recording !== null;
  const chip = live.notice?.kind === "lang";
  const level = live.notice?.kind === "volume";
  // Ошибка у свёрнутого острова показывается своей карточкой: в пилюле её не прочесть.
  const view: View = command ? "command" : trimming ? "replay" : open ? "open" : error ? "error" : alert || (live.notice && !chip && !level) ? "card"
    : level ? "level"
    : recording ? "strip" : chip ? "chip" : "closed";
  const [battery, setBattery] = useState<Battery | null>(null);
  usePoll(async () => setBattery(await call("battery")), 20_000);

  // Карточка о дожде один раз, пока он не начнётся и не кончится.
  const soon = forecast && precipitationSoon(forecast);
  const { show } = live;
  useEffect(() => {
    if (soon && settings.rainWarning) {
      show({ kind: "rain", title: `${soon} в течение часа`, note: `Сейчас ${temperature(forecast.now.temperature)}`, time: 12_000 });
    }
  }, [soon, show]);
  // Пилюле с таймером, загрузкой и значками нужно больше места.
  const thinking = useBusy();
  const [done, setDone] = useState(false);
  const [carrying, setCarrying] = useState(false);
  // Другой персонаж на время музыки.
  const character = (track?.playing && settings.characterMusic) || settings.character;
  const body = hasBody(character);
  // Жидкий край: сам по себе или под персонажем.
  const liquid = character === "liquid" || (body && settings.liquidUnder);
  const closedHeight = SIZES.closed.height + (body && settings.characterLarge ? 14 : 0);
  const musicWidth = track ? MUSIC_WIDTH[settings.pillMusic] : 0;
  const closedWidth = Math.min(
    SIZES.open.width,
    SIZES.closed.width + (schedule.timer ? 110 : 0) + (shelved ? 44 : 0) + (live.download ? (settings.downloadStyle === "icon" ? 30 : 230) : 0) + settings.loadPill.length * 56 +
      (obs.recording ? 44 : 0) + (obs.streaming ? 44 : 0) + (settings.layoutPill ? 30 : 0) + (settings.desktopPill && live.indicators?.desktop ? 40 : 0) + (settings.evVpn && live.indicators?.vpn ? 46 : 0) +
      Math.min(3, settings.batteryMode === "off" ? 0 : live.devices.filter((d) => settings.batteryMode === "always" || d.level <= settings.btThreshold).length) * 54 + (forecast && settings.pillTemperature ? 60 : 0) + (body ? characterSpace(settings.characterLarge) : 0) + (live.agent ? 96 : 0) + (settings.seconds ? 22 : 0) -
      (settings.showClock ? 0 : 50) - (settings.showBattery && battery ? 0 : 62) + musicWidth,
  );
  // Мини-плеер открывается щелчком: иначе до его кнопок не добраться.
  const byClick = track !== null && settings.pillMusic === "mini";

  const bands = useRef<number[]>([]);
  const phase = useRef(0);
  const peak = useRef(0);
  const waveRef = useRef<SVGPathElement>(null);
  const [waveColor, setWaveColor] = useState("");
  const waving = Boolean(track?.playing) && (settings.edgeSpectrum || settings.character === "liquid" || settings.liquidUnder);

  const size = view === "closed" ? { ...SIZES.closed, width: closedWidth, height: closedHeight } : SIZES[view];
  // Прячется только свёрнутый остров: карточки, команды и запись выходят сами.
  const reason = view === "closed" ? hideReason(settings, front, Boolean(track?.playing)) : null;
  const revealable = canReveal(reason, settings);
  const hidden = reason !== null && !(revealed && revealable);
  const listening = waving && !hidden && !hidden0(settings, front) && (view === "closed" || view === "open");
  const waveArt = listening ? track?.art : null;
  useEffect(() => {
    setWaveColor("");
    if (!waveArt) return;
    let cancelled = false;
    void coverColor(waveArt).then((color) => {
      if (!cancelled) setWaveColor(color);
    }, () => {});
    return () => { cancelled = true; };
  }, [waveArt]);
  const gap = settings.shape === "capsule" ? CAPSULE_GAP : 0;
  const festive = holidayNow(settings, new Date());
  useEffect(() => void call("snow_set", { on: festive && settings.screenSnow && !front.fullscreen }), [festive, settings.screenSnow, front.fullscreen]);

  // Короткая радость после удачного действия.
  const lastNotice = live.notice?.id;
  useEffect(() => {
    if (!live.notice || !["screenshot", "downloaded", "video", "replay", "voice", "ocr", "color"].includes(live.notice.kind)) return;
    setDone(true);
    const timer = setTimeout(() => setDone(false), 2500);
    return () => clearTimeout(timer);
  }, [lastNotice]);
  // Нулевая область: клики проходят сквозь остров, и он не раскрывается.
  const passing = view === "closed" && (settings.through || hidden);
  // В Linux курсор вне области ввода не виден вовсе: чтобы вызвать спрятанный
  // остров, у края остаётся тонкая полоска.
  const strip = linux && hidden && revealable;
  const area = passing
    ? { x: CENTER - closedWidth / 2, y: 0, width: strip ? closedWidth : 0, height: strip ? 2 : 0 }
    : hitRect({ ...size, height: size.height + gap }, view === "closed" || view === "strip" ? 4 : 16);

  const pathRef = useRef<SVGPathElement>(null);
  const bodyRef = useRef<HTMLDivElement>(null);
  const cursor = useRef<Cursor>({ x: -999, y: -999 });
  const ripple = liquid && view === "closed" && !hidden && !gap;
  const state = useRef({ view, pinned, size, area, passing, hidden, revealable, byClick, capsule: gap > 0, liquid, ripple });
  state.current = { view, pinned, size, area, passing, hidden, revealable, byClick, capsule: gap > 0, liquid, ripple };

  const motion = useRef({ ...SIZES.closed, vw: 0, vh: 0, pull: 0 });
  const frame = useRef(0);
  const rippleTimer = useRef(0);

  const close = useCallback(() => setOpen(false), []);
  const closeCommand = useCallback((launched = false) => {
    setSpoken("");
    stopTyping(!launched);
    setCommand(false);
  }, []);
  const toggleCommand = useCallback(() => {
    setOpen(false);
    setCommand(true);
  }, []);
  const translate = useCallback((text: string) => {
    setSource("own");
    void send(`Переведи на русский, а если уже на русском — на английский:\n\n${text}`);
    setTab("chat");
    setOpen(true);
  }, []);
  const openTab = useCallback((id: string) => {
    stopTyping();
    setCommand(false);
    if (id === "text") setTextVisited(true);
    setTab(id as TabId);
    setOpen(true);
  }, []);

  // Пружина для размеров. Цикл останавливается, когда всё пришло в покой.
  const animate = useCallback(() => {
    if (frame.current) return;
    let last = performance.now();

    const step = (now: number) => {
      const dt = Math.min((now - last) / 1000, 1 / 30);
      last = now;
      const m = motion.current;
      const goal = state.current.size;
      const c = cursor.current;

      m.vw += ((goal.width - m.width) * 320 - m.vw * 27) * dt;
      m.vh += ((goal.height - m.height) * 320 - m.vh * 27) * dt;
      m.width += m.vw * dt;
      m.height += m.vh * dt;
      m.radius += (goal.radius - m.radius) * Math.min(dt * 12, 1);

      const pullGoal = cursorPull(c, m, state.current.liquid && !state.current.hidden);
      m.pull += (pullGoal - m.pull) * Math.min(dt * 10, 1);

      const { view: shownView } = state.current;
      const spikes = bands.current.length > 0 && (shownView === "closed" || shownView === "open")
        ? { bands: bands.current, phase: phase.current, byFrequency: latestSettings.current.settings.edgeSpectrum }
        : undefined;
      pathRef.current?.setAttribute("d", islandPath({
        center: CENTER, ...m, pullX: c.x, capsule: state.current.capsule, spikes,
        // Под музыку край занят шипами, собственная рябь стихает.
        wave: state.current.ripple && !spikes ? now / 700 : undefined,
      }));
      waveRef.current?.setAttribute("d", spikes
        ? wavePath({
            center: CENTER, width: m.width, radius: m.radius, ...spikes,
            bottom: m.height + (state.current.capsule ? CAPSULE_GAP : 0),
          })
        : "");
      const style = bodyRef.current?.style;
      if (style) {
        const width = `${Math.round(m.width * 100) / 100}px`;
        const height = `${Math.round(m.height * 100) / 100}px`;
        if (style.width !== width) style.width = width;
        if (style.height !== height) style.height = height;
      }

      const settled =
        Math.abs(goal.width - m.width) < 0.2 &&
        Math.abs(goal.height - m.height) < 0.2 &&
        Math.abs(goal.radius - m.radius) < 0.2 &&
        Math.abs(m.vw) + Math.abs(m.vh) < 1 &&
        Math.abs(pullGoal - m.pull) < 0.05;
      // Жидкий край не замирает; кадры берутся реже, когда больше ничего не движется.
      frame.current = settled ? 0 : requestAnimationFrame(step);
      if (settled && state.current.ripple && !spikes) {
        rippleTimer.current = window.setTimeout(() => {
          rippleTimer.current = 0;
          frame.current = requestAnimationFrame(step);
        }, 66);
      }
    };
    clearTimeout(rippleTimer.current);
    frame.current = requestAnimationFrame(step);
  }, []);

  useEffect(() => {
    void call("set_hit_area", { area: state.current.area });
    if (view !== "open" && view !== "command") stopTyping();
    animate();
  }, [view, size.width, size.height, passing, strip, gap, ripple, settings.scale, animate]);

  // Край-эквалайзер: Rust присылает спектр, только пока его просят.
  useEffect(() => {
    if (!listening) return;
    void call("spectrum_set", { on: true });
    const stop = subscribe<number[]>("spectrum", (raw) => {
      const gained = normalize(raw, peak.current);
      peak.current = gained.peak;
      const next = gained.bands;
      bands.current = next.map((v, i) => Math.max(v, (bands.current[i] ?? 0) * 0.7));
      phase.current += 0.45;
      animate();
    });
    return () => {
      stop();
      void call("spectrum_set", { on: false });
      bands.current = [];
      animate();
    };
  }, [listening, animate]);

  useEffect(() => {
    void call("front_window").then(setFront);
    return subscribe<Front>("front", setFront);
  }, []);

  // Над полноэкранной программой окно убирается совсем, чтобы не мешать ей рисовать.
  const gone = hidden && reason === "fullscreen" && !(linux && revealable);
  useEffect(() => {
    if (!gone) return void call("set_window_visible", { on: true });
    const timer = setTimeout(() => void call("set_window_visible", { on: false }), 250);
    return () => clearTimeout(timer);
  }, [gone]);

  // В Wayland обычный слой лежит под программой на весь экран: пока остров там
  // нужен, он поднимается выше неё.
  const above = linux && front.fullscreen && !gone;
  useEffect(() => void call("set_above_fullscreen", { on: above }), [above]);

  // Персонаж засыпает, если курсор долго не двигался.
  useEffect(() => {
    setAsleep(false);
    const timer = setTimeout(() => setAsleep(true), 3 * 60_000);
    return () => clearTimeout(timer);
  }, [look]);

  useEffect(
    () => () => {
      cancelAnimationFrame(frame.current);
      clearTimeout(rippleTimer.current);
      frame.current = 0;
    },
    [],
  );

  // Таймер и напоминания проверяются всегда, даже когда остров свёрнут.
  useEffect(() => {
    if (schedule.timer?.endsAt == null && schedule.reminders.length === 0) return;
    const clock = setInterval(() => {
      const current = scheduleStore.get();
      const now = Date.now();
      if (tick(current, now) !== current) {
        scheduleStore.set((value) => tick(value, now));
        void call("beep", { sound: latestSettings.current.settings.timerSound });
      }
    }, 500);
    return () => clearInterval(clock);
  }, [schedule.timer?.endsAt, schedule.reminders.length]);

  useEffect(() => {
    if (!error) return;
    const timer = setTimeout(() => setError(""), 3500);
    return () => clearTimeout(timer);
  }, [error]);

  // Escape и уход в другое окно возвращают клавиатуру и закрывают остров.
  useEffect(() => {
    const leave = () => {
      if (!isTyping()) return;
      stopTyping();
      setCommand(false);
      if (!state.current.pinned) setOpen(false);
    };
    const key = (e: KeyboardEvent) => e.key === "Escape" && leave();
    window.addEventListener("blur", leave);
    window.addEventListener("keydown", key);
    return () => {
      window.removeEventListener("blur", leave);
      window.removeEventListener("keydown", key);
    };
  }, []);

  useEffect(() => {
    let timer = 0;
    let pending: boolean | null = null;

    const plan = (next: boolean | null) => {
      if (next === pending) return;
      clearTimeout(timer);
      pending = next;
      if (next === null) return;
      const { openDelay, closeDelay } = latestSettings.current.settings;
      timer = window.setTimeout(
        () => {
          pending = null;
          setOpen(next);
        },
        next ? openDelay : closeDelay,
      );
    };

    let reveal = 0;
    let hide = 0;
    // Фокус у сайта ИИ: человек в нём печатает или входит в учётную запись.
    let onSite = false;
    const stops = [
      subscribe<boolean>("site-focus", (focused) => {
        onSite = focused;
        const { view, pinned, area } = state.current;
        if (!focused && view === "open" && !pinned && !contains(area, cursor.current)) plan(false);
      }),
      onCursor((c) => {
        const m = motion.current;
        const pull = state.current.liquid && !state.current.hidden;
        if (cursorPull(c, m, pull) || cursorPull(cursor.current, m, pull)) animate();
        cursor.current = c;
        const { view, pinned, area, passing, hidden, revealable, size } = state.current;
        const inside = contains(area, c);
        setLook((old) => {
          const next = {
            x: Math.round(Math.max(-1, Math.min(1, (c.x - CENTER) / 200)) * 4) / 4,
            y: Math.round(Math.max(-1, Math.min(1, (c.y - 19) / 200)) * 4) / 4,
          };
          return next.x === old.x && next.y === old.y ? old : next;
        });
        if (revealable && view === "closed") {
          const over = Math.abs(c.x - CENTER) < size.width / 2;
          if (hidden && over && c.y >= -1 && c.y <= 2) {
            reveal ||= window.setTimeout(() => setRevealed(true), 300);
          } else {
            clearTimeout(reveal);
            reveal = 0;
          }
          if (!hidden && !(over && c.y < size.height + 36)) {
            hide ||= window.setTimeout(() => setRevealed(false), 700);
          } else {
            clearTimeout(hide);
            hide = 0;
          }
        }
        if (view === "closed") plan(inside && !passing && !state.current.byClick ? true : null);
        // Пока человек печатает, уход курсора остров не закрывает.
        else if (view === "open") plan(!inside && !pinned && !isTyping() && !onSite ? false : null);
        else plan(null);
      }),
      onToggle(() => {
        plan(null);
        stopTyping();
        setCommand(false);
        setOpen((value) => !value);
      }),
      onCommand(() => {
        plan(null);
        if (state.current.view === "command") stopTyping();
        setOpen(false);
        setCommand((value) => !value);
      }),
      subscribe("history", () => {
        plan(null);
        setCommand(false);
        setTab("clipboard");
        setOpen(true);
      }),
      subscribe("paste-plain", () => void call("paste_plain").catch((e) => setError(String(e)))),
      subscribe("voice", () => void recorders.toggleDictation()),
      subscribe("voice-command", () => void recorders.toggleVoiceCommand()),
      subscribe("chat", () => {
        plan(null);
        setCommand(false);
        setTab("chat");
        setOpen(true);
      }),
      subscribe("pill-style", () => {
        const { settings, save } = latestSettings.current;
        const styles = ["normal", "titled", "mini", "lyrics"] as const;
        void save({ pillMusic: styles[(styles.indexOf(settings.pillMusic) + 1) % styles.length] });
      }),
      subscribe("theme", () => {
        const { settings, save } = latestSettings.current;
        void save({ theme: settings.theme === "light" ? "dark" : "light", islandColor: "" });
      }),
      subscribe("fullscreen-hide", () => {
        const { settings, save } = latestSettings.current;
        void save({ hideFullscreen: !settings.hideFullscreen });
      }),
      subscribe("web-ai", () => void call("open_target", { target: "https://chatgpt.com/", admin: false })),
      subscribe("through", () => {
        const { settings, save } = latestSettings.current;
        void save({ through: !settings.through });
      }),
      subscribe("auto-hide", () => {
        const { settings, save } = latestSettings.current;
        void save({ autoHide: !settings.autoHide });
      }),
      subscribe("record", () => void recorders.toggleRecording()),
      onFileDrag((event) => {
        if (isDraggingOut()) return;
        plan(null);
        setCarrying(event.type !== "drop");
        setCommand(false);
        setTab("shelf");
        setOpen(true);
        if (event.type === "drop") addToShelf(event.paths);
      }),
    ];

    return () => {
      clearTimeout(timer);
      stops.forEach((stop) => stop());
    };
  }, [animate, recorders.toggleDictation, recorders.toggleVoiceCommand, recorders.toggleRecording]);

  const isOpen = view === "open";
  const fade =
    (view === "closed" ? (settings.through ? settings.throughOpacity : settings.opacityClosed)
      : view === "open" || view === "command" ? settings.opacityOpen
      : settings.opacityClosed) / 100;

  return (
    <>
      <svg
        className={hidden ? "shape is-hidden" : "shape"}
        style={{ opacity: fade }}
        width={WINDOW_WIDTH}
        height={460}
      >
        <path ref={pathRef} d={islandPath({ center: CENTER, ...SIZES.closed, pullX: 0, pull: 0, capsule: gap > 0 })} />
      </svg>
      <svg className="shape" width={WINDOW_WIDTH} height={460}>
        <path ref={waveRef} className={hidden || !waving ? "wave-line is-hidden" : "wave-line"} style={{ stroke: waveColor || "var(--accent)" }} />
      </svg>

      {view === "closed" && !hidden && festive && (
        <div className={track?.playing ? "festive is-playing" : "festive"}>
          <Holiday width={closedWidth} height={closedHeight + gap} settings={settings} capTop={gap || undefined} />
        </div>
      )}

      <div
        ref={bodyRef}
        data-popup-bounds
        className={`body island-faded is-${view}${hidden ? " is-hidden" : ""}`}
        style={{ width: SIZES.closed.width, height: SIZES.closed.height, top: gap, "--fade": fade } as CSSProperties}
        onClick={() => view === "closed" && byClick && setOpen(true)}
        onWheel={(e) => {
          // Колесо над свёрнутым островом меняет громкость.
          if (view !== "closed") return;
          const step = -Math.sign(e.deltaY) * 2;
          void call("volume").then(async (v) => {
            if (!v) return;
            const level = Math.max(0, Math.min(100, v.level + step));
            await call("set_volume", { level, muted: false });
            // Если слежение за громкостью включено, карточку покажет оно.
            if (!settings.evVolume) live.show({ kind: "volume", title: `Громкость ${level}`, note: v.device, value: String(level), time: 1500 });
          });
        }}
      >
        <Pill active={view === "closed" && !hidden} settings={settings} track={track} indicators={live.indicators} download={live.download} weather={settings.pillTemperature && !settings.hiddenBlocks.includes("weather") ? forecast : null}
          battery={battery}
          agent={live.agent}
          devices={live.devices}
          obs={obs}
          character={
            <Character
              kind={character}
              size={characterSize(settings.characterLarge)}
              look={look}
              mood={
                (carrying ? "file"
                  : alert || live.agent?.state === "waiting" ? "alert"
                  : thinking || live.agent?.state === "working" ? "thinking"
                  : done || live.agent?.state === "done" ? "done"
                  : track?.playing ? "music"
                  : asleep ? "sleep"
                  : "idle") as Mood
              }
            />
          }
        />

        {view === "level" && <NoticeCard notice={live.notice!} dismiss={live.dismiss} onError={setError} onTranslate={translate} onTrim={setTrimming} />}
        {view === "chip" && (
          <div className="chip-card" role="status" aria-label={live.notice!.note}>{live.notice!.title}</div>
        )}
        {view === "error" && (
          <div className="error-card" role="alert">
            <TriangleAlert size={20} />
            <span>{error}</span>
          </div>
        )}
        {view === "card" &&
          (alert ? <Card alert={alert} /> : <NoticeCard notice={live.notice!} dismiss={live.dismiss} onError={setError} onTranslate={translate} onTrim={setTrimming} />)}
        {view === "replay" && (
          <ReplayEditor
            path={trimming}
            close={() => setTrimming("")}
            onDone={(path) => {
              setTrimming("");
              live.show({ kind: "replay", title: "Фрагмент готов", note: fileName(path), value: path, time: 20_000 });
            }}
            onError={setError}
          />
        )}
        {view === "strip" && <RecordStrip recorders={recorders} />}
        {view === "command" && <CommandBar initial={spoken} close={closeCommand} openTab={openTab} onError={setError} />}

        <div className="panel" inert={!isOpen}>
          <header className="bar">
            <nav className="tabs">
              {TABS.filter((t) => !settings.hiddenTabs.includes(t.id) && !settings.hiddenBlocks.includes(t.id)).map(({ id, label, icon: Icon }) => (
                <button
                  key={id}
                  className={id === tab ? "tab is-active" : "tab"}
                  title={label}
                  aria-label={label}
                  aria-pressed={id === tab}
                  onClick={() => {
                    stopTyping();
                    if (id === "text") setTextVisited(true);
                    setTab(id);
                  }}
                >
                  <Icon size={18} />
                  {id === tab && <span>{label}</span>}
                  {id === "shelf" && shelved > 0 && <span className="badge">{shelved}</span>}
                </button>
              ))}
            </nav>
            <div className="tools">
              <button
                className="tool"
                title="Голос в текст (Ctrl+Alt+D)"
                onClick={() => {
                  setOpen(false);
                  void recorders.toggleDictation();
                }}
              >
                <AudioLines size={18} />
              </button>
              <button
                className={pinned ? "tool is-on" : "tool"}
                title="Не закрывать остров"
                aria-pressed={pinned}
                onClick={() => setPinned((value) => !value)}
              >
                <Pin size={18} />
              </button>
              <button className="tool" title="Настройки" onClick={() => void call("settings_open")}>
                <Settings2 size={18} />
              </button>
            </div>
          </header>

          <main className="content">
            <Suspense fallback={null}>
              {tab === "home" ? (
                <Home
                  active={isOpen}
                  close={close}
                  onCommand={toggleCommand}
                  onRecord={() => {
                    setOpen(false);
                    void recorders.toggleRecording();
                  }}
                  onError={setError}
                />
              ) : tab === "clipboard" ? (
                <Clipboard active={isOpen} onError={setError} />
              ) : tab === "shelf" ? (
                <Shelf active={isOpen} onError={setError} />
              ) : tab === "chat" ? (
                <Chat active={isOpen} onError={setError} />
              ) : tab === "note" ? (
                <Note active={isOpen} onError={setError} />
              ) : tab === "weather" ? (
                <Weather onError={setError} />
              ) : tab === "controls" ? (
                <Controls active={isOpen} onError={setError} />
              ) : null}
              {/* Вкладка не размонтируется, чтобы набранный текст не пропадал. */}
              <div className="keep" hidden={tab !== "text"}>
                {textVisited && <TextTools onError={setError} />}
              </div>
            </Suspense>
          </main>
        </div>
        {error && view !== "error" && <div className="toast" role="alert">{error}</div>}
      </div>
    </>
  );
}
