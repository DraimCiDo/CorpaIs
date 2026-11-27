// Настройки приходят из Rust и обновляются во всех окнах сразу.
import { useEffect, useState } from "react";
import { call, subscribe } from "./bridge";

export type Settings = {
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
  holiday: "off" | "on" | "winter";
  hiddenTabs: string[];
  pillTemperature: boolean;
  rainWarning: boolean;
  autoUpdate: boolean;
  hotkeys: Record<string, string>;
};

export const DEFAULTS: Settings = {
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
  character: "none",
  holiday: "off",
  hiddenTabs: [],
  pillTemperature: true,
  rainWarning: true,
  autoUpdate: true,
  hotkeys: {},
};

export const holidayNow = (holiday: Settings["holiday"], date: Date) =>
  holiday === "on" || (holiday === "winter" && (date.getMonth() === 11 || date.getMonth() === 0));

/** Тема и цвет для всего окна. */
function paint({ theme, accent }: Settings, themed: boolean): () => void {
  const root = document.documentElement;
  const media = window.matchMedia("(prefers-color-scheme: light)");
  const apply = () => {
    // Окно настроек всегда тёмное; тему острова в нём показывает предпросмотр.
    root.dataset.theme = !themed ? "dark" : theme === "system" ? (media.matches ? "light" : "dark") : theme;
    root.style.setProperty("--accent", accent);
  };
  apply();
  media.addEventListener("change", apply);
  return () => media.removeEventListener("change", apply);
}

/** `themed: false` — окно не перекрашивается в тему острова, берётся только цвет. */
export function useSettings(themed = true) {
  const [settings, setSettings] = useState<Settings>(DEFAULTS);

  useEffect(() => {
    void call("settings_get").then(setSettings);
    return subscribe<Settings>("settings", setSettings);
  }, []);
  useEffect(() => paint(settings, themed), [settings.theme, settings.accent, themed]);

  /** Сохраняет изменение; возвращает сочетания, которые занять не удалось. */
  const save = (change: Partial<Settings>) => {
    const next = { ...settings, ...change };
    setSettings(next);
    return call("settings_save", { settings: next });
  };

  return { settings, save };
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
