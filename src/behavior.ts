// Чистые правила вида и поведения острова: цвет, часы, когда прятаться.
import type { Settings } from "./settings";

export const ISLAND_COLORS: [color: string, name: string][] = [
  ["", "Как в теме"],
  ["#1c1d24", "Графит"],
  ["#16233f", "Ночь"],
  ["#2b1d52", "Индиго"],
  ["#10302a", "Хвоя"],
  ["#3c1522", "Вино"],
  ["#3a2b20", "Какао"],
  ["#ece4d6", "Песок"],
  ["#dcefe6", "Мята"],
  ["#e6e2f6", "Лаванда"],
];

/** Светлый ли цвет: от этого зависит цвет текста на острове. */
export function isLight(color: string): boolean {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(color.slice(i, i + 2), 16) / 255);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.55;
}

/** Что выбрано в самой Windows: узнаётся при запуске. */
let system24 = true;
export const setSystemClock = (is24: boolean) => (system24 = is24);

export function formatClock(date: Date, format: Settings["timeFormat"], seconds: boolean): string {
  const is24 = format === "auto" ? system24 : format === "24";
  return date.toLocaleTimeString(is24 ? "ru-RU" : "en-US", {
    hour: "2-digit",
    minute: "2-digit",
    second: seconds ? "2-digit" : undefined,
    hourCycle: is24 ? "h23" : "h12",
  });
}

/** Что сейчас впереди (приходит из Rust). */
export type Front = { process: string; desktop: boolean; fullscreen: boolean; covering: boolean };

export const NOTHING_IN_FRONT: Front = { process: "", desktop: true, fullscreen: false, covering: false };

export type HideReason = "fullscreen" | "app" | "auto" | null;

/** Почему свёрнутый остров сейчас должен уйти с экрана. */
export function hideReason(s: Settings, front: Front, music: boolean): HideReason {
  const listed = s.apps.includes(front.process);
  // «Оставлять»: перед такой программой остров не прячется вообще.
  if (listed && s.appMode === "keep") return null;
  const covers = !s.onlyWhenCovering || front.covering;
  if (front.fullscreen && s.hideFullscreen) return "fullscreen";
  if (listed && covers) return "app";
  if (!s.autoHide || !covers) return null;
  if (s.keepOnDesktop && front.desktop) return null;
  if (s.keepOnMusic && music) return null;
  return "auto";
}

/** Можно ли вызвать спрятанный остров курсором у верхнего края. */
export const canReveal = (reason: HideReason, s: Settings) =>
  reason !== null && (reason !== "fullscreen" || s.revealOverFullscreen);

/** Ответ на действие самого человека: приходит и с выключенными карточками. */
const ANSWERS = ["screenshot", "color", "qr", "ocr", "voice", "video", "mic"];
export const isWanted = (kind: string, popups: boolean) => popups || ANSWERS.includes(kind);
