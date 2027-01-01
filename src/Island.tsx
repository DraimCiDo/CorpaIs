import { tr } from "./islandI18n";
import { CSSProperties, lazy, Suspense, useCallback, useEffect, useRef, useState } from "react";
import { usePoll } from "./usePoll";
import { observe } from "./startup";
import { coverColor, normalize, wavePath } from "./wave";
import { AudioLines, Pin, Settings2, TriangleAlert } from "lucide-react";
import { TABS } from "./tabs/list";
import { quickPanelSize } from "./tabs/quickControls";
import { Battery, Cursor, Rect, call, onCommand, onCursor, onFileDrag, onToggle, subscribe } from "./bridge";
import { ASK_WIDTH, AskCard } from "./AskCard";
import { Card } from "./Card";
import { CommandBar } from "./CommandBar";
import { send, useBusy } from "./ai";
import { Character, Mood, characterSize, hasBody } from "./Character";
import { tickAmbient } from "./ambient";
import { Holiday } from "./Holiday";
import { type Settings, holidayNow, useSettings } from "./settings";
import { effectiveGlassOpacity, useGlass } from "./glass";
import { useLive } from "./live";
import { Front, NOTHING_IN_FRONT, canReveal, hideReason } from "./behavior";
import { useTrack } from "./useTrack";
import { useObs } from "./obs";
import { useLyrics } from "./lyrics";
import { MiniPlayer, PLAYER, PLAYER_WIDE } from "./MiniPlayer";
import { RecordStrip } from "./RecordStrip";
import { ReplayEditor } from "./ReplayEditor";
import { isDraggingOut } from "./drag";
import { useRecorders } from "./useRecorders";
import { precipitationSoon, temperature, useForecast } from "./weather";
import { NoticeCard } from "./NoticeCard";
import { Pill, PrivacyDots } from "./Pill";
import { tick } from "./schedule";
import { islandPath } from "./shape";
import { spikeDepth } from "./wave";
import { useStore } from "./store";
import { addToShelf, scheduleStore, shelfStore } from "./stores";
import { isTyping, stopTyping } from "./typing";
import { setService } from "./services";
import { fileName, linux } from "./platform";

const Home = lazy(() => import("./tabs/Home").then((m) => ({ default: m.Home })));
const Weather = lazy(() => import("./tabs/Weather").then((m) => ({ default: m.Weather })));
const Controls = lazy(() => import("./tabs/Controls").then((m) => ({ default: m.Controls })));
const Clipboard = lazy(() => import("./tabs/Clipboard").then((m) => ({ default: m.Clipboard })));
const Shelf = lazy(() => import("./tabs/Shelf").then((m) => ({ default: m.Shelf })));
const Chat = lazy(() => import("./tabs/Chat").then((m) => ({ default: m.Chat })));
const Note = lazy(() => import("./tabs/Note").then((m) => ({ default: m.Note })));
const Notices = lazy(() => import("./tabs/Notices").then((m) => ({ default: m.Notices })));
const ScreenTime = lazy(() => import("./tabs/ScreenTime").then((m) => ({ default: m.ScreenTime })));
const Tasks = lazy(() => import("./tabs/Tasks").then((m) => ({ default: m.Tasks })));
const Convert = lazy(() => import("./tabs/Convert").then((m) => ({ default: m.Convert })));
const TextTools = lazy(() => import("./tabs/TextTools").then((m) => ({ default: m.TextTools })));

/** Должно совпадать с шириной окна в tauri.conf.json. */
const WINDOW_WIDTH = 1000;
const CENTER = WINDOW_WIDTH / 2;

type View = "closed" | "open" | "card" | "command" | "strip" | "chip" | "level" | "error" | "replay" | "ask" | "player" | "copied";
type Size = { width: number; height: number; radius: number };

const SIZES: Record<View, Size> = {
  /** Ширина — по содержимому пилюли. */
  closed: { width: 250, height: 38, radius: 18 },
  open: { width: 680, height: 420, radius: 34 },
  card: { width: 460, height: 78, radius: 28 },
  command: { width: 600, height: 400, radius: 30 },
  strip: { width: 340, height: 42, radius: 20 },
  chip: { width: 108, height: 38, radius: 18 },
  level: { width: 280, height: 44, radius: 22 },
  error: { width: 440, height: 66, radius: 26 },
  replay: { width: 560, height: 170, radius: 28 },
  ask: { width: ASK_WIDTH, height: 120, radius: 32 },
  player: PLAYER,
  copied: { width: 330, height: 58, radius: 24 },
};

type TabId = (typeof TABS)[number]["id"];

/** Меньше пилюля не бывает; шире — только до размеров раскрытого острова. */
const MIN_PILL = 150;
/** Самая длинная пилюля: по бокам остаётся место для скруглений. */
const MAX_PILL = WINDOW_WIDTH - 40;
/** На «Главной» с компактным плеером остров ниже. */
const COMPACT_HOME = 332;
/** Агент ждёт: край мерцает этим цветом. */
const ASK_COLOR = "#f0a020";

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

export function Island({ initialSettings, initialFront, waitForPolicy = false }: { initialSettings?: Settings; initialFront?: Front; waitForPolicy?: boolean } = {}) {
  const [open, setOpen] = useState(false);
  const [command, setCommand] = useState(false);
  const [pillWidth, setPillWidth] = useState(0);
  const [pillHeight, setPillHeight] = useState(0);
  const measurePill = useCallback((width: number, height: number) => {
    setPillWidth(width);
    setPillHeight(height);
  }, []);
  const [askHeight, setAskHeight] = useState(SIZES.ask.height);
  const [pinned, setPinned] = useState(false);
  const [tab, setTab] = useState<TabId>("home");
  const [textVisited, setTextVisited] = useState(false);
  const [convertVisited, setConvertVisited] = useState(false);
  const [toConvert, setToConvert] = useState<string[]>([]);
  const [error, setError] = useState("");
  const [spoken, setSpoken] = useState("");
  const [trimming, setTrimming] = useState("");
  const schedule = useStore(scheduleStore);
  const shelved = useStore(shelfStore).length;

  const { settings, save, ready: settingsReady } = useSettings(true, initialSettings);
  const enabled = settingsReady && settings.islandEnabled;
  const live = useLive(setError, settings);
  const obs = useObs(settings.obs, settings.obsPort, settings.obsPassword);
  const latestSettings = useRef({ settings, save, enabled });
  latestSettings.current = { settings, save, enabled };
  const [revealed, setRevealed] = useState(false);
  const [front, setFront] = useState<Front>(initialFront ?? NOTHING_IN_FRONT);
  const [frontReady, setFrontReady] = useState(Boolean(initialFront));
  const policyReady = !waitForPolicy || (settingsReady && frontReady);
  const { track, refresh } = useTrack(2000);
  const lyricsOn = settings.pillMusic === "lyrics";
  const lines = useLyrics(track, lyricsOn);
  const [look, setLook] = useState({ x: 0, y: 0 });
  const [asleep, setAsleep] = useState(false);
  const alert = schedule.alerts[0];
  const recorders = useRecorders({
    islandEnabled: enabled,
    onError: setError,
    // Сказанное голосом открывает командную строку с этим текстом.
    onCommandText: (text) => {
      if (!latestSettings.current.enabled) return;
      setSpoken(text.replace(/[.!?]+$/, ""));
      setOpen(false);
      setCommand(true);
    },
    onText: (text) => live.show({ kind: "voice", title: text, note: tr("Надиктовано · в буфере", "Dictated · copied"), value: text, time: 10_000 }),
    onVideo: (path) => live.show({ kind: "video", title: tr("Запись готова", "Recording ready"), note: fileName(path), value: path, time: 10_000 }),
    onSpeechReady: () => live.show({ kind: "voice", title: tr("Голос готов", "Voice ready"), note: tr("Нажмите сочетание ещё раз и говорите", "Press the shortcut again and speak"), time: 10_000 }),
  });
  const { forecast } = useForecast();
  const recording = recorders.voice !== null || recorders.recording !== null;
  const chip = live.notice?.kind === "lang";
  const level = live.notice?.kind === "volume";
  // Ошибка у свёрнутого острова показывается своей карточкой: в пилюле её не прочесть.
  const ask = live.asks[0];
  // После паузы плеер ещё стоит: музыку часто сразу включают обратно.
  const [sounding, setSounding] = useState(false);
  useEffect(() => {
    if (track?.playing) return setSounding(true);
    const timer = setTimeout(() => setSounding(false), track ? 20_000 : 0);
    return () => clearTimeout(timer);
  }, [track?.playing, track === null]);
  // «Отдельно»: загрузка встаёт и на место плеера.
  const player = track !== null && (track.playing || sounding) && (lyricsOn || settings.pillMusic === "mini")
    && !(live.download && settings.downloadStyle === "separate");
  const view: View = !enabled ? "closed" : command ? "command" : trimming ? "replay" : open ? "open" : ask ? "ask" : error ? "error" : alert ? "card"
    : live.notice?.kind === "copied" ? "copied"
    : live.notice && !chip && !level ? "card"
    : level ? "level"
    : recording ? "strip" : chip ? "chip" : player ? "player" : "closed";
  /** Остров в покое: ничего не открыто и не показано поверх. */
  const resting = view === "closed" || view === "player";
  const [battery, setBattery] = useState<Battery | null>(null);
  usePoll(async () => setBattery(await call("battery")), 20_000);

  // Карточка о дожде один раз, пока он не начнётся и не кончится.
  const soon = forecast && precipitationSoon(forecast);
  const { show } = live;
  useEffect(() => {
    if (soon && settings.rainWarning) {
      show({ kind: "rain", title: tr(`${soon} в течение часа`, `${soon === "Дождь" ? "Rain" : "Snow"} within an hour`), note: tr(`Сейчас ${temperature(forecast.now.temperature)}`, `Now: ${temperature(forecast.now.temperature)}`), time: 12_000 });
    }
  }, [soon, show]);
  const thinking = useBusy() !== null;
  const [done, setDone] = useState(false);
  const [carrying, setCarrying] = useState(false);
  // Другой персонаж на время музыки.
  const character = (track?.playing && settings.characterMusic) || settings.character;
  const body = hasBody(character);
  // Жидкий край: сам по себе или под персонажем.
  const liquid = character === "liquid" || (body && settings.liquidUnder);
  const closedHeight = SIZES.closed.height + (body && settings.characterLarge ? 14 : 0);
  const maxPill = Math.round(Math.min(MAX_PILL, window.screen.width / (settings.scale / 100) - 40));
  const closedWidth = Math.round(Math.min(maxPill, Math.max(MIN_PILL, pillWidth)));

  const bands = useRef<number[]>([]);
  const phase = useRef(0);
  const peak = useRef(0);
  const waveRef = useRef<SVGPathElement>(null);
  const [waveColor, setWaveColor] = useState("");
  const waving = Boolean(track?.playing) && (settings.edgeSpectrum || settings.character === "liquid" || settings.liquidUnder);

  const quick = tab === "controls";
  const quickSize = quickPanelSize(window.screen.availWidth || window.screen.width, window.screen.availHeight || window.screen.height, settings.scale);
  const openWidth = quick ? quickSize.width : SIZES.open.width;
  const openHeight = quick ? quickSize.height : tab === "home" && settings.homePlayer === "compact" && !settings.hiddenBlocks.includes("player") ? COMPACT_HOME : SIZES.open.height;
  const playerWidth = lines.length ? PLAYER_WIDE : PLAYER.width;
  const size = view === "closed" ? { ...SIZES.closed, width: closedWidth, height: closedHeight }
    : view === "ask" ? { ...SIZES.ask, height: askHeight }
    : view === "player" ? { ...PLAYER, width: playerWidth, height: PLAYER.height + (pillHeight && pillHeight + 8) }
    : view === "open" ? { ...SIZES.open, width: openWidth, height: openHeight }
    : SIZES[view];
  // Прячется только свёрнутый остров: карточки, команды и запись выходят сами.
  const reason = resting ? hideReason(settings, front, Boolean(track?.playing)) : null;
  const revealable = canReveal(reason, settings);
  const hidden = !enabled || (reason !== null && !(revealed && revealable));
  const listening = enabled && waving && !hidden && !hidden0(settings, front) && (resting || view === "open");
  // Цвет обложки нужен и волне, и столбикам в пилюле.
  const waveArt = hidden ? null : track?.art;
  useEffect(() => {
    setWaveColor("");
    if (!waveArt) return;
    let cancelled = false;
    void coverColor(waveArt).then((color) => {
      if (!cancelled) setWaveColor(color);
    }, () => {});
    return () => { cancelled = true; };
  }, [waveArt]);
  const gap = settings.shape === "capsule" ? settings.gap : 0;
  const holiday = holidayNow(settings, new Date());
  const festive = enabled && holiday && settings.holidayPlace !== "dock";
  useEffect(() => { if (policyReady) void call("snow_set", { on: holiday && settings.screenSnow && !front.fullscreen }); }, [policyReady, holiday, settings.screenSnow, front.fullscreen]);

  // Короткая радость после удачного действия.
  const lastNotice = live.notice?.id;
  useEffect(() => {
    if (!live.notice || !["screenshot", "downloaded", "video", "replay", "voice", "ocr", "color"].includes(live.notice.kind)) return;
    setDone(true);
    const timer = setTimeout(() => setDone(false), 2500);
    return () => clearTimeout(timer);
  }, [lastNotice]);
  // Нулевая область: клики проходят сквозь остров, и он не раскрывается.
  const passing = resting && (settings.through || hidden);
  // В Linux курсор вне области ввода не виден вовсе: чтобы вызвать спрятанный
  // остров, у края остаётся тонкая полоска.
  const strip = enabled && linux && hidden && revealable;
  const area = !enabled ? { x: 0, y: 0, width: 0, height: 0 } : passing
    ? { x: CENTER - size.width / 2, y: 0, width: strip ? size.width : 0, height: strip ? 2 : 0 }
    : hitRect({ ...size, height: size.height + gap }, resting || view === "strip" ? 4 : 16);

  const pathRef = useRef<SVGPathElement>(null);
  const bodyRef = useRef<HTMLDivElement>(null);
  const cursor = useRef<Cursor>({ x: -999, y: -999 });
  const ripple = enabled && ((liquid && view === "closed" && !hidden && !gap) || view === "ask");
  const lampsRef = useRef<HTMLDivElement>(null);
  const { requested, painted, putGlass } = useGlass(settings);
  /** Видно ли размытие: у спрятанного острова его нет, у выезжающего оно ждёт конца пути. */
  const [frosted, setFrosted] = useState(false);
  const state = useRef({ view, resting, pinned, size, area, passing, hidden, revealable, gap, liquid, ripple, tab, frosted });
  state.current = { view, resting, pinned, size, area, passing, hidden, revealable, gap, liquid, ripple, tab, frosted };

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
    if (!latestSettings.current.enabled) return;
    setOpen(false);
    setCommand(true);
  }, []);
  const translate = useCallback((text: string) => {
    if (!latestSettings.current.enabled) return;
    setService("island");
    void send("island", `Переведи на русский, а если уже на русском — на английский:\n\n${text}`);
    setTab("chat");
    setOpen(true);
  }, []);
  const openTab = useCallback((id: string) => {
    if (!latestSettings.current.enabled) return;
    stopTyping();
    setCommand(false);
    if (id === "text") setTextVisited(true);
    if (id === "convert") setConvertVisited(true);
    setTab(id as TabId);
    setOpen(true);
  }, []);

  // Пружина для размеров. Цикл останавливается, когда всё пришло в покой.
  const animate = useCallback(() => {
    if (frame.current || !latestSettings.current.enabled) return;
    let last = performance.now();

    const step = (now: number) => {
      if (!latestSettings.current.enabled) { frame.current = 0; return; }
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
      const spikes = shownView === "ask"
        ? { bands: [0.3], phase: now / 180, byFrequency: false }
        : bands.current.length > 0 && (shownView === "closed" || shownView === "open" || shownView === "player")
          ? { bands: bands.current, phase: phase.current, byFrequency: latestSettings.current.settings.edgeSpectrum }
          : undefined;
      pathRef.current?.setAttribute("d", islandPath({
        center: CENTER, ...m, pullX: c.x, gap: state.current.gap, spikes,
        // Под музыку край занят шипами, собственная рябь стихает.
        wave: state.current.ripple && !spikes ? now / 700 : undefined,
      }));
      waveRef.current?.setAttribute("d", spikes
        ? wavePath({
            center: CENTER, width: m.width, radius: m.radius, ...spikes,
            bottom: m.height + state.current.gap,
          })
        : "");
      // Лампочки висят на крае и качаются вместе с ним.
      for (const lamp of lampsRef.current?.querySelectorAll<HTMLElement>("[data-x]") ?? []) {
        const depth = spikes ? spikeDepth(Number(lamp.dataset.x), m.radius, m.width - m.radius, spikes) : 0;
        lamp.style.translate = depth ? `0 ${depth.toFixed(1)}px` : "";
      }
      const style = bodyRef.current?.style;
      if (style) {
        const width = `${Math.round(m.width * 100) / 100}px`;
        const height = `${Math.round(m.height * 100) / 100}px`;
        if (style.width !== width) style.width = width;
        if (style.height !== height) style.height = height;
      }

      const { gap: under, frosted, hidden, ripple: movingEdge } = state.current;
      // A rectangular backdrop stays inside the pill's SVG; its animated river
      // edge can dip a couple of pixels above the nominal bottom.
      const height = movingEdge && !under ? Math.max(1, m.height - 2) : m.height;
      const round = Math.min(m.radius, under ? height / 2 : height - 14, m.width / 2);
      if (frosted && !hidden) putGlass([{ x: CENTER - m.width / 2, y: under, width: m.width, height, radius: under ? [round, round, round, round] : [0, 0, round, round] }], window.devicePixelRatio);

      const settled =
        Math.abs(goal.width - m.width) < 0.2 &&
        Math.abs(goal.height - m.height) < 0.2 &&
        Math.abs(goal.radius - m.radius) < 0.2 &&
        Math.abs(m.vw) + Math.abs(m.vh) < 1 &&
        Math.abs(pullGoal - m.pull) < 0.05;
      // Жидкий край не замирает; кадры берутся реже, когда больше ничего не движется.
      frame.current = settled ? 0 : requestAnimationFrame(step);
      if (settled && state.current.ripple && (!spikes || shownView === "ask")) {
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
    if (!enabled || (view !== "open" && view !== "command")) stopTyping();
    animate();
  }, [enabled, view, size.width, size.height, passing, strip, gap, ripple, settings.scale, animate]);

  useEffect(() => {
    if (!requested || hidden || !enabled) {
      putGlass([], 1);
      setFrosted(false);
      return;
    }
    const timer = setTimeout(() => setFrosted(true), 220);
    return () => clearTimeout(timer);
  }, [requested, hidden, enabled, putGlass]);
  useEffect(() => {
    animate();
    // Масштаб страницы меняется вместе с размером окна.
    window.addEventListener("resize", animate);
    return () => window.removeEventListener("resize", animate);
  }, [frosted, animate]);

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
      tickAmbient();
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
    return observe("front", () => call("front_window"), (v) => { setFront(v); setFrontReady(true); });
  }, []);

  // Над полноэкранной программой окно убирается совсем, чтобы не мешать ей рисовать.
  const gone = !enabled || (hidden && reason === "fullscreen" && !(linux && revealable));
  useEffect(() => {
    if (!enabled) return void call("set_window_visible", { on: false });
    if (!policyReady) return;
    if (!gone) return void call("set_window_visible", { on: true });
    const timer = setTimeout(() => void call("set_window_visible", { on: false }), 250);
    return () => clearTimeout(timer);
  }, [enabled, gone, policyReady]);

  // Disable immediately, not after a hover timeout. Keep the mounted data layer
  // and its recorders/timers intact; nothing visual resumes unless re-enabled.
  useEffect(() => {
    if (enabled) return;
    setOpen(false);
    setCommand(false);
    setPinned(false);
    setRevealed(false);
    setCarrying(false);
    setTrimming("");
    setSpoken("");
    setError("");
    stopTyping();
    cancelAnimationFrame(frame.current);
    clearTimeout(rippleTimer.current);
    frame.current = 0;
  }, [enabled]);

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
      if (!latestSettings.current.enabled) next = null;
      if (next === pending) return;
      clearTimeout(timer);
      pending = next;
      if (next === null) return;
      const { openDelay, closeDelay } = latestSettings.current.settings;
      timer = window.setTimeout(
        () => {
          pending = null;
          if (!next) setOpen(false);
          else if (latestSettings.current.enabled) setOpen(true);
        },
        next ? openDelay : closeDelay,
      );
    };

    // A clicked range can take keyboard focus for arrow keys. This isn't a text
    // editor and must not pin the island after the pointer leaves.
    const planOpen = (inside: boolean) => {
      const { tab, pinned } = state.current;
      const holding = tab === "controls" && !!document.querySelector(".quick-controls [data-dragging]");
      plan(!inside && !pinned && !holding && (tab === "controls" || !isTyping()) ? false : null);
    };
    const afterDrag = (e: PointerEvent) => {
      if (!latestSettings.current.enabled) return;
      if (state.current.view === "open" && state.current.tab === "controls" &&
          e.target instanceof Element && e.target.closest(".quick-level")) {
        planOpen(contains(state.current.area, { x: e.clientX, y: e.clientY }));
      }
    };
    window.addEventListener("pointerup", afterDrag);
    window.addEventListener("pointercancel", afterDrag);
    let reveal = 0;
    let hide = 0;
    const stops = [
      onCursor((c) => {
        if (!latestSettings.current.enabled) return;
        const m = motion.current;
        const pull = state.current.liquid && !state.current.hidden;
        if (cursorPull(c, m, pull) || cursorPull(cursor.current, m, pull)) animate();
        cursor.current = c;
        const { view, resting, area, passing, hidden, revealable, size } = state.current;
        const inside = contains(area, c);
        setLook((old) => {
          const next = {
            x: Math.round(Math.max(-1, Math.min(1, (c.x - CENTER) / 200)) * 4) / 4,
            y: Math.round(Math.max(-1, Math.min(1, (c.y - 19) / 200)) * 4) / 4,
          };
          return next.x === old.x && next.y === old.y ? old : next;
        });
        if (revealable && resting) {
          const over = Math.abs(c.x - CENTER) < size.width / 2;
          if (hidden && over && c.y >= -1 && c.y <= 2) {
            reveal ||= window.setTimeout(() => { if (latestSettings.current.enabled) setRevealed(true); }, 300);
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
        // Кнопки в пилюле нажимаются, не раскрывая остров.
        const holding = view === "closed" && inside && document.elementFromPoint(c.x, c.y)?.closest("[data-hold]");
        const byHover = latestSettings.current.settings.openOn === "hover";
        if (view === "closed") plan(byHover && inside && !passing && !holding ? true : null);
        // Плеер под курсором не раскрывается: в нём нажимают кнопки.
        // Пока человек печатает, уход курсора остров не закрывает.
        else if (view === "open") planOpen(inside);
        else plan(null);
      }),
      onToggle(() => {
        if (!latestSettings.current.enabled) return;
        plan(null);
        stopTyping();
        setCommand(false);
        setOpen((value) => !value);
      }),
      onCommand(() => {
        if (!latestSettings.current.enabled) return;
        plan(null);
        if (state.current.view === "command") stopTyping();
        setOpen(false);
        setCommand((value) => !value);
      }),
      subscribe("history", () => {
        if (!latestSettings.current.enabled) return;
        plan(null);
        setCommand(false);
        setTab("clipboard");
        setOpen(true);
      }),
      subscribe("paste-plain", () => void call("paste_plain").catch((e) => setError(String(e)))),
      subscribe("voice", () => void recorders.toggleDictation()),
      subscribe("voice-command", () => { if (latestSettings.current.enabled) void recorders.toggleVoiceCommand(); }),
      subscribe("chat", () => {
        if (!latestSettings.current.enabled) return;
        plan(null);
        setCommand(false);
        setTab("chat");
        setOpen(true);
      }),
      subscribe("pill-style", () => {
        if (!latestSettings.current.enabled) return;
        const { settings, save } = latestSettings.current;
        const styles = ["normal", "titled", "mini", "lyrics"] as const;
        void save({ pillMusic: styles[(styles.indexOf(settings.pillMusic) + 1) % styles.length] });
      }),
      subscribe("theme", () => {
        if (!latestSettings.current.enabled) return;
        const { settings, save } = latestSettings.current;
        void save({ theme: settings.theme === "light" ? "dark" : "light", islandColor: "" });
      }),
      subscribe("fullscreen-hide", () => {
        if (!latestSettings.current.enabled) return;
        const { settings, save } = latestSettings.current;
        void save({ hideFullscreen: !settings.hideFullscreen });
      }),
      subscribe("web-ai", () => void call("open_target", { target: "https://chatgpt.com/", admin: false })),
      subscribe("through", () => {
        if (!latestSettings.current.enabled) return;
        const { settings, save } = latestSettings.current;
        void save({ through: !settings.through });
      }),
      subscribe("auto-hide", () => {
        if (!latestSettings.current.enabled) return;
        const { settings, save } = latestSettings.current;
        void save({ autoHide: !settings.autoHide });
      }),
      // Из своего Поиска в «Пуске».
      subscribe<string>("open-tab", (id) => {
        plan(null);
        openTab(id);
      }),
      subscribe("record", () => void recorders.toggleRecording()),
      onFileDrag((event) => {
        if (!latestSettings.current.enabled || isDraggingOut()) return;
        plan(null);
        setCarrying(event.type !== "drop");
        setCommand(false);
        // Файл ложится на полку или идёт в «Преобразование», если его открывали
        // последним. Другую из них выбирают, проведя файлом над её значком.
        const over = document.elementFromPoint(event.x, event.y)?.closest<HTMLElement>("[data-tab]")?.dataset.tab;
        const wanted = over === "convert" || over === "shelf" ? over : state.current.tab === "convert" ? "convert" : "shelf";
        if (wanted === "convert") setConvertVisited(true);
        setTab(wanted);
        setOpen(true);
        if (event.type === "drop") wanted === "convert" ? setToConvert(event.paths) : addToShelf(event.paths);
      }),
    ];

    return () => {
      clearTimeout(timer);
      clearTimeout(reveal);
      clearTimeout(hide);
      window.removeEventListener("pointerup", afterDrag);
      window.removeEventListener("pointercancel", afterDrag);
      stops.forEach((stop) => stop());
    };
  }, [enabled, animate, recorders.toggleDictation, recorders.toggleVoiceCommand, recorders.toggleRecording]);

  // Запрос агента виден сразу: раскрытый остров уступает место, если в нём не печатают.
  useEffect(() => {
    if (ask && !isTyping() && !state.current.pinned) setOpen(false);
  }, [ask?.id]);

  const toggleLyrics = () => void save({ pillMusic: lyricsOn ? "mini" : "lyrics" });
  // Спрятанный остров уезжает за край целиком, какой бы высоты ни был.
  const away = { "--away": `${-size.height - 24}px` } as CSSProperties;

  const isOpen = view === "open";
  // Панель грузится при первом раскрытии; дальше хранит черновики и выбранную вкладку.
  const [panelVisited, setPanelVisited] = useState(false);
  useEffect(() => { if (isOpen) setPanelVisited(true); }, [isOpen]);
  const tabs = TABS.filter((t) => !settings.hiddenTabs.includes(t.id) && !settings.hiddenBlocks.includes(t.id));
  const fade = effectiveGlassOpacity(
    resting ? (settings.through ? settings.throughOpacity : settings.opacityClosed)
      : view === "open" || view === "command" ? settings.opacityOpen
      : settings.opacityClosed, painted && !hidden && enabled) / 100;

  return (
    <div data-island-enabled={enabled} hidden={!enabled} inert={!enabled} style={{ display: enabled ? "contents" : "none" }}>
      <svg
        className={`shape${hidden ? " is-hidden" : ""}${view === "ask" ? " is-asking" : ""}`}
        style={{ opacity: fade, ...away }}
        width={WINDOW_WIDTH}
        height={460}
      >
        <defs>
          <linearGradient id="quick-tint" x1="0" x2="0.35" y1="0" y2="1">
            <stop offset="0" stopColor="color-mix(in srgb, var(--bg) 78%, var(--accent))" />
            <stop offset="1" stopColor="color-mix(in srgb, var(--bg) 74%, color-mix(in srgb, var(--accent), #b87897))" />
          </linearGradient>
          <linearGradient id="player-tint" gradientUnits="userSpaceOnUse" x1="0" x2="0" y1={size.height * 0.45} y2={size.height}>
            <stop offset="0" stopColor="var(--bg)" />
            <stop offset="1" stopColor={`color-mix(in srgb, var(--bg), ${waveColor || "var(--accent)"} 24%)`} />
          </linearGradient>
        </defs>
        <path ref={pathRef} style={view === "player" ? { fill: "url(#player-tint)" } : isOpen && quick ? { fill: "url(#quick-tint)" } : undefined} d={islandPath({ center: CENTER, ...SIZES.closed, pullX: 0, pull: 0, gap })} />
      </svg>
      <svg className="shape" width={WINDOW_WIDTH} height={460}>
        <path ref={waveRef} className={view !== "ask" && (hidden || !waving) ? "wave-line is-hidden" : "wave-line"} style={{ stroke: view === "ask" ? ASK_COLOR : waveColor || "var(--accent)" }} />
      </svg>

      {resting && !hidden && festive && (
        <div className={track?.playing ? "festive is-playing" : "festive"}>
          <Holiday width={size.width} height={size.height} radius={size.radius} gap={gap} settings={settings} lamps={lampsRef} />
        </div>
      )}

      <div
        ref={bodyRef}
        data-popup-bounds
        className={`body island-faded is-${view}${hidden ? " is-hidden" : ""}`}
        style={{ width: SIZES.closed.width, height: SIZES.closed.height, top: gap, "--fade": fade, "--cover": waveColor || "var(--accent)", ...away } as CSSProperties}
        onClick={(e) => {
          const byClick = view === "player" || (view === "closed" && settings.openOn === "click");
          if (byClick && !passing && !(e.target as Element).closest("button, [data-hold]")) setOpen(true);
        }}
        onWheel={(e) => {
          // Колесо над свёрнутым островом меняет громкость.
          if (!resting) return;
          const step = -Math.sign(e.deltaY) * 2;
          void call("volume").then(async (v) => {
            if (!v) return;
            const level = Math.max(0, Math.min(100, v.level + step));
            await call("set_volume", { level, muted: false });
            // Если слежение за громкостью включено, карточку покажет оно.
            if (!settings.evVolume) live.show({ kind: "volume", title: tr(`Громкость ${level}`, `Volume ${level}`), note: v.device, value: String(level), time: 1500 });
          });
        }}
      >
        <Pill player={player} maxWidth={player ? playerWidth - 40 : maxPill} active={resting && !hidden} onSize={measurePill} settings={settings} track={track} indicators={live.indicators} download={live.download} weather={settings.pillTemperature && !settings.hiddenBlocks.includes("weather") ? forecast : null}
          battery={battery}
          agent={live.agent}
          devices={live.devices}
          obs={obs}
          replay={live.replay}
          onError={setError}
          character={
            <Character
              kind={character}
              size={characterSize(settings.characterLarge)}
              look={look}
              mood={
                (carrying ? "file"
                  : alert || ask || live.agent?.state === "waiting" ? "alert"
                  : thinking || live.agent?.state === "working" ? "thinking"
                  : done || live.agent?.state === "done" ? "done"
                  : track?.playing ? "music"
                  : asleep ? "sleep"
                  : "idle") as Mood
              }
            />
          }
        />

        {view === "ask" && (
          <AskCard key={ask.id} ask={ask} more={live.asks.length - 1} onAnswer={live.answer} onHeight={setAskHeight} />
        )}
        {view === "player" && (
          <MiniPlayer
            track={track!}
            refresh={refresh}
            lines={lines}
            lyricsOn={lyricsOn}
            onLyrics={toggleLyrics}
            onExpand={() => setOpen(true)}
            settings={settings}
            dots={<PrivacyDots settings={settings} indicators={live.indicators} />}
            weather={settings.pillTemperature && !settings.hiddenBlocks.includes("weather") ? forecast : null}
          />
        )}
        {(view === "level" || view === "copied") && <NoticeCard notice={live.notice!} dismiss={live.dismiss} onError={setError} onTranslate={translate} onTrim={setTrimming} />}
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
              live.show({ kind: "replay", title: tr("Фрагмент готов", "Clip ready"), note: fileName(path), value: path, time: 20_000 });
            }}
            onError={setError}
          />
        )}
        {view === "strip" && <RecordStrip recorders={recorders} />}
        {view === "command" && <CommandBar initial={spoken} close={closeCommand} openTab={openTab} onError={setError} />}

        {(isOpen || panelVisited) && <div className={quick ? "panel quick-panel" : "panel"} style={{ width: openWidth, height: openHeight }} inert={!isOpen}>
          <header className={tabs.length > 8 ? "bar is-crowded" : "bar"}>
            <nav className="tabs">
              {tabs.map(({ id, label, icon: Icon }) => (
                <button
                  key={id}
                  data-tab={id}
                  className={id === tab ? "tab is-active" : "tab"}
                  title={label}
                  aria-label={label}
                  aria-pressed={id === tab}
                  onClick={() => {
                    stopTyping();
                    if (id === "text") setTextVisited(true);
    if (id === "convert") setConvertVisited(true);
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
                title={tr("Голос в текст (Ctrl+Alt+D)", "Voice to text (Ctrl+Alt+D)")}
                onClick={() => {
                  setOpen(false);
                  void recorders.toggleDictation();
                }}
              >
                <AudioLines size={18} />
              </button>
              <button
                className={pinned ? "tool is-on" : "tool"}
                title={tr("Не закрывать остров", "Keep island open")}
                aria-pressed={pinned}
                onClick={() => setPinned((value) => !value)}
              >
                <Pin size={18} />
              </button>
              <button className="tool" title={tr("Настройки", "Settings")} onClick={() => void call("settings_open")}>
                <Settings2 size={18} />
              </button>
            </div>
          </header>

          <main className="content">
            <Suspense fallback={null}>
              {tab === "home" ? (
                <Home
                  settings={settings}
                  save={save}
                  active={isOpen}
                  replay={live.replay}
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
                <Shelf active={isOpen} settings={settings} save={save} onError={setError} />
              ) : tab === "chat" ? (
                <Chat active={isOpen} onError={setError} />
              ) : tab === "note" ? (
                <Note active={isOpen} onError={setError} />
              ) : tab === "weather" ? (
                <Weather onError={setError} />
              ) : tab === "notices" ? (
                <Notices active={isOpen} settings={settings} save={save} onError={setError} />
              ) : tab === "time" ? (
                <ScreenTime active={isOpen} settings={settings} save={save} onError={setError} />
              ) : tab === "tasks" ? (
                <Tasks active={isOpen} onError={setError} />
              ) : tab === "controls" ? (
                <Controls active={isOpen} onError={setError} />
              ) : null}
              {/* Вкладка не размонтируется, чтобы набранный текст не пропадал. */}
              <div className="keep" hidden={tab !== "text"}>
                {textVisited && <TextTools onError={setError} />}
              </div>
              <div className="keep" hidden={tab !== "convert"}>
                {convertVisited && <Convert incoming={toConvert} taken={() => setToConvert([])} show={() => openTab("convert")} onError={setError} />}
              </div>
            </Suspense>
          </main>
        </div>}
        {error && view !== "error" && <div className="toast" role="alert">{error}</div>}
      </div>
    </div>
  );
}
