// Что показывает командная строка по набранному.
import {
  AppWindow,
  Calculator,
  Clock,
  File,
  Globe,
  LucideIcon,
  Lock,
  Power,
  QrCode,
  Ruler,
  Sparkles,
  SquareTerminal,
  Timer,
  Zap,
} from "lucide-react";
import { send } from "./ai";
import { setService } from "./services";
import { SearchHit, call } from "./bridge";
import type { Source } from "./searchFlow";
import { calculate, convertUnits, currencyRequest, exchange, formatNumber } from "./calc";
import { parseDuration, parseReminder, parseTimer } from "./phrase";
import { addReminder, countdown, startTimer } from "./schedule";
import { current } from "./settings";
import { scheduleStore } from "./stores";
import { linux } from "./platform";

export type Result = {
  id: string;
  icon: LucideIcon;
  title: string;
  hint: string;
  run: (options: { admin: boolean; folder: boolean }) => unknown;
  /** Запускает программу: фокус прежнему окну возвращать не нужно. */
  launches?: boolean;
  /** Срабатывает со второго нажатия Enter. */
  confirm?: boolean;
  /** Программа или файл: по нему берётся значок. */
  target?: string;
  source?: Source;
  rank?: number;
  gameUrl?: string;
  /** Показывает QR-код вместо закрытия. */
  qr?: string;
};

type Actions = { openTab: (tab: string) => void };

const when = new Intl.DateTimeFormat("ru-RU", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });

const copy = (value: number) => () => call("copy_text", { text: String(Math.round(value * 1e8) / 1e8) });

const later = (task: () => Promise<void>) => void setTimeout(() => void task().catch(console.error), 300);

/** «яркость 50», «brightness 50». */
export function brightnessRequest(query: string): number | null {
  const match = /^(?:яркость|brightness)\s+(\d{1,3})\s*%?$/i.exec(query.trim());
  const level = match ? Number(match[1]) : NaN;
  return level <= 100 ? level : null;
}

function ownCommands({ openTab }: Actions): [keywords: string, Result][] {
  const make = (id: string, keywords: string, title: string, icon: LucideIcon, run: Result["run"], extra?: Partial<Result>) =>
    [`${title} ${keywords}`.toLowerCase(), { id, title, icon, run, hint: "CorpaIs", ...extra }] as [string, Result];
  const tab = (id: string, title: string, keywords: string) =>
    make(`tab-${id}`, keywords, title, AppWindow, () => openTab(id));

  return [
    tab("clipboard", "История буфера", "clipboard"),
    tab("shelf", "Полка с файлами", "shelf"),
    tab("text", "Инструменты для текста", "text"),
    tab("note", "Заметки и напоминания", "note timer таймер"),
    // Снимок ждёт, пока уйдёт сама строка, иначе фокус достанется ей.
    make("snip", "screenshot snip", "Скриншот области", Zap, () => later(() => call("capture_start", { mode: "shot" })), { launches: true }),
    make("screen", "screenshot", "Скриншот экрана", Zap, () => later(() => call("capture_start", { mode: "screen" }))),
    make("color", "color picker", "Пипетка", Zap, () => later(() => call("capture_start", { mode: "color" })), { launches: true }),
    make("qr-screen", "qr код scan", "QR-код с экрана", QrCode, () => later(() => call("capture_start", { mode: "qr" })), { launches: true }),
    make("wifi", "wifi вайфай сеть", "Wi-Fi: вкл. / выкл.", Zap, async () => {
      const { wifi } = await call("switches");
      await call("set_radio", { kind: "wifi", on: !wifi });
    }),
    make("bluetooth", "bluetooth блютуз", "Bluetooth: вкл. / выкл.", Zap, async () => {
      const { bluetooth } = await call("switches");
      await call("set_radio", { kind: "bluetooth", on: !bluetooth });
    }),
    make("theme", "theme тема dark тёмная светлая", linux ? "Тема системы: тёмная / светлая" : "Тема Windows: тёмная / светлая", Zap, async () => {
      const { dark } = await call("switches");
      await call("set_dark", { on: !dark });
    }),
    make("mic", "mic microphone", "Микрофон: выключить / включить", Zap, () => call("toggle_mic")),
    make("sleep", "sleep", "Сон", Power, () => call("sleep_computer"), { confirm: true }),
    make("ocr", "ocr распознать", "Текст с экрана", Zap, () => later(() => call("capture_start", { mode: "ocr" })), { launches: true }),
    tab("chat", "Чат с ИИ", "chat ai"),
    tab("weather", "Погода", "weather прогноз"),
    tab("controls", "Управление", "controls нагрузка яркость"),
    make("lock", "lock блокировка", "Заблокировать компьютер", Lock, () => call("power_action", { action: "lock", seconds: 0 })),
    make("cancel", "cancel shutdown", "Отменить выключение", Power, () => call("power_action", { action: "cancel", seconds: 0 })),
  ];
}

/** «выключи компьютер через 30 минут», «перезагрузка». */
export function powerRequest(query: string): { action: "shutdown" | "restart"; seconds: number } | null {
  const match = /^(выключ[а-яё]*|shutdown|перезагр[а-яё]*|перезапус[а-яё]*|restart|reboot)(?:\s+(?:компьютер|комп|пк|pc))?(?:\s+(?:через|in)\s+(.+))?$/i.exec(query.trim());
  if (!match) return null;
  const action = /^(выключ|shutdown)/i.test(match[1]) ? "shutdown" : "restart";
  if (!match[2]) return { action, seconds: 0 };
  const text = match[2].trim();
  const delay = /^(час|минуту)$/i.test(text) ? { seconds: text.toLowerCase() === "час" ? 3600 : 60, label: "" } : parseDuration(text);
  return delay && !delay.label ? { action, seconds: delay.seconds } : null;
}

/** Все команды острова: для выбора в своём Поиске. */
export const allCommands = (actions: Actions): Result[] => ownCommands(actions).map(([, result]) => result);

/** То, что считается сразу, без обращения к системе. */
export function instantResults(query: string, actions: Actions): Result[] {
  const text = query.trim();
  if (!text) return [];

  if (text.startsWith(">")) {
    const line = text.slice(1).trim();
    return line
      ? [{ id: "cmd", icon: SquareTerminal, title: line, hint: linux ? "Выполнить в терминале" : "Выполнить в cmd", launches: true, run: () => call("run_console", { line }) }]
      : [];
  }
  const qr = /^qr\s+(.+)$/i.exec(text);
  if (qr) return [{ id: "qr", icon: QrCode, title: `QR-код: ${qr[1]}`, hint: "Показать", qr: qr[1], run: () => {} }];

  const results: Result[] = [];
  const sum = calculate(text);
  if (sum !== null) {
    results.push({ id: "calc", icon: Calculator, title: `= ${formatNumber(sum)}`, hint: "Копировать", run: copy(sum) });
  }
  const converted = convertUnits(text);
  if (converted) {
    results.push({ id: "unit", icon: Ruler, title: `= ${formatNumber(converted.value)} ${converted.unit}`, hint: "Копировать", run: copy(converted.value) });
  }

  const timer = parseTimer(text);
  if (timer) {
    results.push({
      id: "timer",
      icon: Timer,
      title: `Таймер ${countdown(timer.seconds * 1000)}${timer.label && ` · ${timer.label}`}`,
      hint: "Запустить",
      run: () => scheduleStore.set((s) => startTimer(s, timer, Date.now())),
    });
  }
  if (/^(напомни|remind)/i.test(text)) {
    const reminder = parseReminder(text, new Date());
    if (reminder) {
      results.push({
        id: "reminder",
        icon: Clock,
        title: `${reminder.text} — ${when.format(reminder.at)}${reminder.days.length ? ", повтор" : ""}`,
        hint: "Напомнить",
        run: () => scheduleStore.set((s) => addReminder(s, reminder, Date.now())),
      });
    }
  }
  const power = powerRequest(text);
  if (power) {
    const verb = power.action === "shutdown" ? "Выключить" : "Перезагрузить";
    results.push({
      id: "power",
      icon: Power,
      title: `${verb} компьютер${power.seconds ? ` через ${countdown(power.seconds * 1000)}` : " сейчас"}`,
      hint: "Enter дважды",
      confirm: true,
      run: () => call("power_action", power),
    });
  }

  const level = brightnessRequest(text);
  if (level !== null) {
    results.push({
      id: "brightness",
      icon: Zap,
      title: `Яркость ${level} %`,
      hint: "Применить",
      run: () => call("set_brightness", { index: null, level }),
    });
  }

  const needle = text.toLowerCase();
  results.push(...ownCommands(actions).filter(([keys]) => needle.length > 1 && ` ${keys}`.includes(` ${needle}`)).map(([, r]) => r));
  return results;
}

let rates: { at: number; values: Promise<Record<string, number>> } | null = null;

function currencyRates(): Promise<Record<string, number>> {
  if (!rates || Date.now() - rates.at > 3_600_000) {
    const values = fetch("https://www.cbr-xml-daily.ru/daily_json.js")
      .then((r) => r.json())
      .then((data: { Valute: Record<string, { Value: number; Nominal: number }> }) =>
        Object.fromEntries(Object.entries(data.Valute).map(([code, v]) => [code, v.Value / v.Nominal])),
      );
    rates = { at: Date.now(), values };
    // Неудачный запрос не должен запоминаться на час.
    values.catch(() => (rates = null));
  }
  return rates.values;
}

const found = (source: Source) => (item: SearchHit): Result => {
  // Keep the native Shell target for icons/context menus. A verified Steam row
  // launches the canonical client URI, independent of any desktop shortcut.
  const launch = source === "apps" ? item.game_url ?? item.target : item.target;
  const hint = source === "files" ? item.target
    : launch.startsWith("steam://rungameid/") ? "Игра · Steam"
    : launch.startsWith("com.epicgames.launcher://apps/") ? "Игра · Epic Games" : "Программа";
  return {
    id: item.target, target: item.target, source, rank: item.rank, gameUrl: item.game_url,
    icon: source === "apps" ? AppWindow : File, title: item.name, hint, launches: true,
    run: ({ admin, folder }) => folder && source === "files"
      ? call("reveal", { path: item.target }) : call("open_target", { target: launch, admin }),
  };
};

export async function searchSource(source: Source, query: string, limit: number): Promise<Result[]> {
  const cmd = source === "apps" ? "find_apps" : "find_files";
  return (await call(cmd, { query, limit })).map(found(source));
}

export async function searchDeep(query: string, limit: number): Promise<Result[]> {
  return (await call("find_deep_files", { query, limit })).map((item) => ({ ...found("files")(item), run: ({ folder }) => call("deep_open", { target: item.target, folder }) }));
}

export const fileSearchConfig = () => {
  const settings = current();
  return { enabled: !settings.hiddenBlocks.includes("files"), folders: settings.searchFolders };
};

export async function currencyResult(text: string): Promise<Result[]> {
  const request = currencyRequest(text);
  if (!request) return [];
  try {
    const value = exchange(request, await currencyRates());
    if (value !== null) return [{ id: "money", icon: Ruler, title: `= ${formatNumber(value)} ${request.to}`, hint: "Курс ЦБ РФ · копировать", run: copy(value) }];
  } catch (error) { console.error(error); }
  return [];
}

export const askResult = (query: string, { openTab }: Actions): Result => ({
  id: "tab-ask",
  icon: Sparkles,
  title: `Спросить ИИ: «${query}»`,
  hint: "Чат",
  run: () => {
    setService("island");
    void send("island", query);
    openTab("chat");
  },
});

const ENGINES = {
  google: ["Google", "https://www.google.com/search?q="],
  yandex: ["Яндекс", "https://yandex.ru/search/?text="],
  bing: ["Bing", "https://www.bing.com/search?q="],
  duckduckgo: ["DuckDuckGo", "https://duckduckgo.com/?q="],
} as const;

export const webResult = (query: string): Result => {
  const [name, address] = ENGINES[current().searchEngine] ?? ENGINES.google;
  return {
    id: "web",
    icon: Globe,
    title: `Искать в интернете: «${query}»`,
    hint: name,
    launches: true,
    run: () => call("open_target", { target: address + encodeURIComponent(query), admin: false }),
  };
};
