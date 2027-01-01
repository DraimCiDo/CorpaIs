import { normalizeLanguage, type Language } from "./i18n";
// Настройки приходят из Rust и обновляются во всех окнах сразу.
import { useEffect, useState } from "react";
import { isLight, setSystemClock } from "./behavior";
import { call } from "./bridge";
import { observe } from "./startup";
import type { Pin } from "./dock/groups";

export type DockSettings = {
  enabled: boolean;
  /** Парит над краем или прижата к нему. */
  shape: "island" | "edge";
  width: "fit" | "full";
  edge: "bottom" | "top";
  offset: number;
  gap: number;
  size: number;
  icon: number;
  opacity: number;
  autoHide: "off" | "maximized" | "always";
  screens: "primary" | "all";
  ownWindows: boolean;
  tray: "off" | "primary" | "all";
  trayShown: string[];
  trayHidden: string[];
  start: boolean;
  startLook: "windows" | "accent" | "island" | "dots" | "custom";
  startImage: string;
  /** Цвета кнопок и самих окон; пусто — обычный. */
  startTint: string;
  searchTint: string;
  startColor: string;
  searchColor: string;
  startSize: number;
  startIcon: number;
  startColumns: number;
  startPlain: boolean;
  startNames: boolean;
  startFirst: "pins" | "all";
  startApps: "list" | "grid";
  startHero: boolean;
  startPlayer: boolean;
  startAside: boolean;
  startFresh: boolean;
  searchWidth: number;
  searchTop: number;
  searchCount: number;
  searchIcon: number;
  searchButtons: boolean;
  searchStrip: boolean;
  startOpens: "own" | "windows";
  search: boolean;
  searchOpens: "own" | "windows";
  winKey: boolean;
  network: boolean;
  sound: boolean;
  battery: boolean;
  layout: boolean;
  clock: boolean;
  showDesktop: boolean;
  altTab: boolean;
  altLook: "row" | "grid" | "list" | "icons";
  altSize: number;
  altDim: number;
  altTone: "app" | "accent";
  altMinimized: boolean;
  altOwnScreen: boolean;
  altDelay: number;
  /** Окна одной программы: живые картинки или список. */
  groupLook: "pictures" | "list";
  groupHover: boolean;
  zoom: boolean;
  middleCloses: boolean;
  pins: Pin[];
  startPins: Pin[];
  searchPins: Pin[];
  recent: boolean;
  imported: boolean;
};

export type Settings = {
  language: Language;
  islandEnabled: boolean;
  autostart: boolean;
  hideFullscreen: boolean;
  autoHide: boolean;
  through: boolean;
  showInCapture: boolean;
  monitor: number;
  offset: number;
  scale: number;
  theme: "dark" | "light" | "system";
  accent: string;
  opacityClosed: number;
  opacityOpen: number;
  seconds: boolean;
  character: string;
  holiday: "off" | "always" | "dates";
  holidayFrom: string;
  holidayTo: string;
  /** Где праздник: на острове, на панели задач или везде. */
  holidayPlace: "island" | "dock" | "both";
  snow: boolean;
  snowCap: boolean;
  garland: "off" | "blink" | "wave" | "music";
  snowDensity: number;
  screenSnow: boolean;
  characterMusic: string;
  liquidUnder: boolean;
  characterLarge: boolean;
  cardTime: "short" | "normal" | "long";
  evVolume: boolean;
  /** Клавиши громкости забирает остров: полоска Windows не появляется. */
  volumeOnlyIsland: boolean;
  evPrivacy: boolean;
  evDownloads: boolean;
  /** Вместе с остальной пилюлей или вместо неё. */
  downloadStyle: "together" | "separate";
  downloadIgnore: string[];
  downloadFolder: string;
  evLayout: boolean;
  evCaps: boolean;
  batteryMode: "off" | "low" | "always";
  hiddenDevices: string[];
  obs: boolean;
  obsPort: number;
  obsPassword: string;
  btThreshold: number;
  loadPill: string[];
  /** Кнопка раскладки и значок Caps Lock в пилюле. */
  pillLayout: boolean;
  pillCaps: boolean;
  desktopPill: boolean;
  evSteam: boolean;
  evQbittorrent: boolean;
  evReplays: boolean;
  replayApp: string;
  /** Состояние записи ReplayLite и кнопки управления ею. */
  replayControl: boolean;
  evVpn: boolean;
  vpnGeo: boolean;
  evAgents: boolean;
  /** Отвечать агентам с острова, а не только видеть их состояние. */
  agentAsk: boolean;
  evCopy: boolean;
  /** Уведомления телефона из «Связи с Windows». */
  phoneNotices: boolean;
  timerSound: "asterisk" | "exclamation" | "hand" | "none";
  hiddenBlocks: string[];
  searchFolders: string[];
  searchEngine: "google" | "yandex" | "bing" | "duckduckgo";
  historySize: number;
  clipboardIgnore: string[];
  recordFps: number;
  recordHigh: boolean;
  recordSound: boolean;
  recordFolder: string;
  shotMarkup: boolean;
  shotFolder: string;
  units: "c" | "f";
  hiddenTabs: string[];
  pillTemperature: boolean;
  rainWarning: boolean;
  autoUpdate: boolean;
  shape: "notch" | "capsule";
  islandColor: string;
  throughOpacity: number;
  /** Размытый фон окон. */
  blur: boolean;
  openDelay: number;
  closeDelay: number;
  showClock: boolean;
  showBattery: boolean;
  timeFormat: "auto" | "24" | "12";
  keepOnDesktop: boolean;
  keepOnMusic: boolean;
  onlyWhenCovering: boolean;
  appMode: "hide" | "keep";
  apps: string[];
  revealOverFullscreen: boolean;
  yieldHotkeys: boolean;
  /** ИИ, которые видны на вкладке «Чат». */
  chats: string[];
  underTaskbar: boolean;
  gpu: boolean;
  pillMusic: "normal" | "titled" | "mini" | "lyrics";
  homePlayer: "mirror" | "fill" | "compact";
  hiddenPlayers: string[];
  player: string;
  volumeDevice: string;
  micDevice: string;
  edgeSpectrum: boolean;
  /** Отступ парящего острова от края. */
  gap: number;
  openOn: "hover" | "click";
  /** Всплывающие карточки: выключены — молчат все. */
  popups: boolean;
  evDevices: boolean;
  evNotices: boolean;
  screenTime: boolean;
  loadHistory: boolean;
  dock: DockSettings;
  hotkeys: Record<string, string>;
};

/** Последние известные настройки для кода вне компонентов. */
let latest: Settings | null = null;
const remember = (s: Settings) => (latest = s);
export const current = (): Settings => latest ?? DEFAULTS;

export const DOCK: DockSettings = {
  enabled: false,
  shape: "island",
  width: "fit",
  edge: "bottom",
  offset: 0,
  gap: 8,
  size: 48,
  icon: 100,
  opacity: 88,
  autoHide: "maximized",
  screens: "primary",
  ownWindows: false,
  tray: "primary",
  trayShown: [],
  trayHidden: [],
  start: true,
  startLook: "windows",
  startImage: "",
  startTint: "",
  searchTint: "",
  startColor: "",
  searchColor: "",
  startSize: 100,
  startIcon: 100,
  startColumns: 5,
  startPlain: false,
  startNames: true,
  startFirst: "pins",
  startApps: "list",
  startHero: true,
  startPlayer: true,
  startAside: true,
  startFresh: true,
  searchWidth: 560,
  searchTop: 20,
  searchCount: 9,
  searchIcon: 100,
  searchButtons: true,
  searchStrip: true,
  startOpens: "own",
  search: true,
  searchOpens: "own",
  winKey: true,
  network: true,
  sound: true,
  battery: true,
  layout: true,
  clock: true,
  showDesktop: false,
  altTab: false,
  altLook: "row",
  altSize: 100,
  altDim: 67,
  altTone: "app",
  altMinimized: true,
  altOwnScreen: false,
  altDelay: 90,
  groupLook: "pictures",
  groupHover: false,
  zoom: true,
  middleCloses: true,
  pins: [],
  startPins: [],
  searchPins: [],
  recent: true,
  imported: false,
};

export const DEFAULTS: Settings = {
  language: "ru",
  islandEnabled: true,
  autostart: false,
  hideFullscreen: true,
  autoHide: false,
  through: false,
  showInCapture: false,
  monitor: 0,
  offset: 0,
  scale: 100,
  theme: "dark",
  accent: "#8ea2ff",
  opacityClosed: 100,
  opacityOpen: 100,
  seconds: false,
  character: "liquid",
  holiday: "off",
  holidayFrom: "12-15",
  holidayTo: "01-15",
  holidayPlace: "island",
  snow: true,
  snowCap: true,
  garland: "blink",
  snowDensity: 100,
  screenSnow: false,
  characterMusic: "",
  liquidUnder: true,
  characterLarge: false,
  cardTime: "normal",
  evVolume: true,
  volumeOnlyIsland: true,
  evPrivacy: true,
  evDownloads: true,
  downloadStyle: "together",
  downloadIgnore: [],
  downloadFolder: "",
  evLayout: true,
  evCaps: true,
  batteryMode: "low",
  hiddenDevices: [],
  obs: false,
  obsPort: 4455,
  obsPassword: "",
  btThreshold: 20,
  loadPill: [],
  pillLayout: true,
  pillCaps: true,
  desktopPill: false,
  evSteam: true,
  evQbittorrent: false,
  evReplays: true,
  replayApp: "",
  replayControl: true,
  evVpn: true,
  vpnGeo: false,
  evAgents: true,
  agentAsk: true,
  evCopy: true,
  phoneNotices: false,
  timerSound: "asterisk",
  hiddenBlocks: [],
  searchFolders: [],
  searchEngine: "google",
  historySize: 200,
  clipboardIgnore: [],
  recordFps: 30,
  recordHigh: false,
  recordSound: true,
  recordFolder: "",
  shotMarkup: true,
  shotFolder: "",
  units: "c",
  hiddenTabs: [],
  pillTemperature: true,
  rainWarning: true,
  autoUpdate: true,
  shape: "notch",
  islandColor: "",
  throughOpacity: 45,
  blur: false,
  openDelay: 150,
  closeDelay: 350,
  showClock: true,
  showBattery: true,
  timeFormat: "auto",
  keepOnDesktop: true,
  keepOnMusic: false,
  onlyWhenCovering: false,
  appMode: "hide",
  apps: [],
  revealOverFullscreen: false,
  yieldHotkeys: false,
  chats: ["island", "chatgpt", "deepseek"],
  underTaskbar: true,
  gpu: true,
  pillMusic: "normal",
  homePlayer: "mirror",
  hiddenPlayers: [],
  player: "",
  volumeDevice: "",
  micDevice: "",
  edgeSpectrum: false,
  gap: 6,
  openOn: "hover",
  popups: true,
  evDevices: true,
  evNotices: false,
  screenTime: true,
  loadHistory: true,
  dock: DOCK,
  hotkeys: {},
};

/** Идёт ли праздник сегодня. Промежуток может переходить через Новый год. */
export function holidayNow(s: Pick<Settings, "holiday" | "holidayFrom" | "holidayTo">, date: Date): boolean {
  if (s.holiday !== "dates") return s.holiday === "always";
  const today = `${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
  return s.holidayFrom <= s.holidayTo
    ? today >= s.holidayFrom && today <= s.holidayTo
    : today >= s.holidayFrom || today <= s.holidayTo;
}

/** Тема и цвет для всего окна. */
function paint({ theme, accent, islandColor }: Settings, themed: boolean): () => void {
  const root = document.documentElement;
  const media = window.matchMedia("(prefers-color-scheme: light)");
  const apply = () => {
    // Окно настроек всегда тёмное; тему острова в нём показывает предпросмотр.
    const chosen = theme === "system" ? (media.matches ? "light" : "dark") : theme;
    // Свой цвет острова сам решает, каким быть тексту.
    root.dataset.theme = !themed ? "dark" : islandColor ? (isLight(islandColor) ? "light" : "dark") : chosen;
    root.style.setProperty("--accent", accent);
    if (themed && islandColor) {
      root.style.setProperty("--bg", islandColor);
    } else {
      root.style.removeProperty("--bg");
    }
  };
  apply();
  media.addEventListener("change", apply);
  return () => media.removeEventListener("change", apply);
}

/** `themed: false` — окно не перекрашивается в тему острова, берётся только цвет. */
export function useSettings(themed = true, initial?: Settings) {
  const [settings, setSettings] = useState<Settings>(() => initial ? remember({ ...DEFAULTS, ...initial, language: normalizeLanguage(initial.language), dock: { ...DOCK, ...initial.dock } }) : DEFAULTS);
  const [ready, setReady] = useState(Boolean(initial));

  useEffect(() => {
    const apply = (saved: Settings) => { setSettings(remember({ ...DEFAULTS, ...saved, language: normalizeLanguage(saved.language), dock: { ...DOCK, ...saved.dock } })); setReady(true); };
    void call("system_24h").then(setSystemClock);
    // Командной строке и погоде настройки нужны вне компонентов.
    return observe("settings", () => call("settings_get"), apply);
  }, []);
  useEffect(() => paint(settings, themed), [settings.theme, settings.accent, settings.islandColor, themed]);

  /** Сохраняет изменение; возвращает сочетания, которые занять не удалось. */
  const save = (change: Partial<Settings>) => {
    const next = { ...settings, ...change };
    setSettings(next);
    return call("settings_save", { settings: next });
  };

  return { settings, save, ready };
}

const KEY_NAMES: Record<string, string> = {
  Space: "space", Enter: "enter", Tab: "tab", Backspace: "backspace", Delete: "delete",
  Insert: "insert", Home: "home", End: "end", PageUp: "pageup", PageDown: "pagedown",
  ArrowUp: "up", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right",
  Backquote: "`", Minus: "-", Equal: "=", BracketLeft: "[", BracketRight: "]",
  Semicolon: ";", Quote: "'", Comma: ",", Period: ".", Slash: "/", Backslash: "\\",
};

/** Сочетание из нажатия. `null`, пока нажаты только модификаторы или без них. */
export function hotkeyFrom(e: { code: string; ctrlKey: boolean; altKey: boolean; shiftKey: boolean; metaKey: boolean }): string | null {
  const key =
    /^Key([A-Z])$/.exec(e.code)?.[1].toLowerCase() ??
    /^Digit(\d)$/.exec(e.code)?.[1] ??
    (/^F\d{1,2}$/.test(e.code) ? e.code.toLowerCase() : KEY_NAMES[e.code]);
  if (!key) return null;
  const modifiers = [e.ctrlKey && "ctrl", e.altKey && "alt", e.shiftKey && "shift", e.metaKey && "super"].filter(Boolean);
  // Одиночная буква отняла бы её у всех программ.
  if (!e.ctrlKey && !e.altKey && !e.metaKey && !/^f\d/.test(key)) return null;
  return [...modifiers, key].join("+");
}
