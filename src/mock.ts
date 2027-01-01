import { manager } from "./taskmgr/mock";
import { files } from "./files/mock";
import { fileName } from "./platform";
import type { Devices, Screen, Switches, Volume, AppVolume } from "./bridge";
import type { Pin } from "./dock/groups";
import type { DockSettings } from "./settings";
import { pinIndex, pinKey, type PinOperation, type PinScope } from "./dock/pinModel";
// Примеры данных для просмотра интерфейса в браузере.
const minutes = (n: number) => Date.now() - n * 60_000;

/** В консоли браузера ответы можно менять: `answers.media = null`. */
export const answers: Record<string, unknown> = {
  battery: { percent: 82, charging: false },
  clips: [
    { id: 1, text: "https://tauri.app", preview: null, source: "chrome", created: minutes(1), pinned: true },
    { id: 2, text: "npm run tauri dev", preview: null, source: "WindowsTerminal", created: minutes(4), pinned: false },
    { id: 3, text: "Встречу перенесли на четверг, 15:00.", preview: null, source: "Telegram", created: minutes(31), pinned: false },
  ],
  clipboard_text: "ghbdtn! Этот текст набрали не в той раскладке.",
  media: { key: "demo", source: "demo.exe", title: "Название трека", artist: "Исполнитель", playing: true, position: 85, duration: 215, art: null },
  volume: { level: 62, muted: false, device: "Динамики" },
  shortcuts: ["Проводник", "Блокнот", "PowerShell"].map((name) => ({ name, target: name, icon: null })),
  switches: { wifi: true, bluetooth: true, network: "Домашняя сеть", wifiName: "Домашняя сеть", energySaver: false, dark: true },
  bluetooth_devices: [{ name: "Наушники", connected: true, battery: 80 }],
  brightness: [{ name: "Монитор", level: 40 }],
  load_meter: { cpu: 39, memory: 61, gpu: 12, down: 2_300_000, up: 165_000 },
  qbit_port: null,
  qbit_download: null,
  settings_get: {
    language: "ru", islandEnabled: true,
    autostart: false, hideFullscreen: true, autoHide: false, through: false, showInCapture: false,
    monitor: 0, offset: 0, scale: 100, theme: "dark", accent: "#8ea2ff", opacityClosed: 100,
    opacityOpen: 100, seconds: false, character: "cat", holiday: "off", hiddenTabs: [], pillTemperature: true, rainWarning: true, autoUpdate: true,
    hotkeys: { toggle: "ctrl+alt+i", command: "alt+space" },
  },
  settings_save: [],
  notices: { allowed: true, list: [
    { id: 1, app: "Telegram", source: "tg", title: "Мама", text: "Купи, пожалуйста, хлеба", time: minutes(3) },
    { id: 2, app: "Telegram", source: "tg", title: "Рабочий чат", text: "Созвон переносим на 16:00, ссылка та же", time: minutes(12) },
    { id: 3, app: "Почта", source: "mail", title: "Счёт за декабрь", text: "Новое письмо", time: minutes(75) },
  ] },
  notices_remove: null,
  screen_time: Array.from({ length: 7 }, (_, i) => {
    const day = new Date();
    day.setDate(day.getDate() - i);
    const part = [1, 0.8, 1.2, 0.5, 0.9, 0.3, 0.7][i];
    return {
      day: [day.getFullYear(), String(day.getMonth() + 1).padStart(2, "0"), String(day.getDate()).padStart(2, "0")].join("-"),
      programs: [["Visual Studio Code", 9200], ["Браузер", 6100], ["Telegram", 2400], ["Проводник", 700], ["Музыка", 300]].map(([name, s]) => ({ name, path: `C:\\${name}.exe`, seconds: Math.round(Number(s) * part) })),
    };
  }),
  task_list: [["Браузер", 12.4, 1900, 14], ["Visual Studio Code", 3.1, 1200, 9], ["Telegram", 0.4, 310, 1], ["Проводник", 0.2, 180, 1], ["dwm", 1.5, 140, 1]].map(([name, cpu, mb, n]) => ({
    name, path: `C:\\${name}.exe`, cpu, memory: Number(mb) * 1_048_576, vital: name === "dwm", kind: name === "dwm" ? "system" : name === "Visual Studio Code" ? "background" : "app",
    members: Array.from({ length: Number(n) }, (_, i) => ({ pid: i + 100, name: `${name}.exe` })),
  })),
  ...manager,
  ...files,
  convert_pick: ["C:\\Видео\\клип.mp4", "C:\\Видео\\урок.mkv"],
  convert: "C:\\Видео\\клип.wav",
  dock_status: { rival: "" },
  dock_state: {
    covered: [false], fullscreen: [false],
    windows: [
      { id: 1, title: "Документы — Проводник", app: "Microsoft.Windows.Explorer", exe: "C:\\Windows\\explorer.exe", name: "Проводник", screen: 0, active: false, flashing: false, minimized: false },
      { id: 2, end_task: { id: 2, pid: 200, started: "100" }, title: "main.rs — CorpaIs", app: "", exe: "C:\\Apps\\Code.exe", name: "Code", screen: 0, active: true, flashing: false, minimized: false },
      { id: 3, end_task: { id: 3, pid: 200, started: "100" }, title: "README.md — CorpaIs", app: "", exe: "C:\\Apps\\Code.exe", name: "Code", screen: 0, active: false, flashing: false, minimized: false },
      { id: 4, end_task: { id: 4, pid: 201, started: "101" }, title: "Мама: перезвони", app: "", exe: "C:\\Apps\\Telegram.exe", name: "Telegram", screen: 0, active: false, flashing: true, minimized: true },
    ],
  },
  dock_end_task: null,
  dock_tray: [
    { key: "steam.exe|1", movable: true, id: "1", tip: "Steam", picture: null, promoted: true },
    { key: "telegram.exe|1", movable: true, id: "2", tip: "Telegram", picture: null, promoted: true },
    { key: "nv.exe|1", movable: true, id: "3", tip: "Параметры NVIDIA", picture: null, promoted: false },
  ],
  dock_pin: { name: "Программа", target: "app", app: "", exe: "" },
  dock_windows_pins: [],
  pictures_ratio: [1.6, 1.2, 0.8, 1.78],
  start_view: "start",
  recent_files: [
    { name: "Отчёт за декабрь.docx", path: "C:\\Docs\\Отчёт за декабрь.docx", time: minutes(12) },
    { name: "смета.xlsx", path: "C:\\Docs\\смета.xlsx", time: minutes(95) },
    { name: "отпуск.jpg", path: "C:\\Docs\\отпуск.jpg", time: minutes(3000) },
  ],
  account: { name: "Пользователь", picture: null, hibernate: true, folders: [["Документы", "a"], ["Загрузки", "b"], ["Изображения", "c"], ["Музыка", "d"]] },
  wallpaper: null,
  switcher_view: { open: true, step: 1, windows: [["Документы", 1.4], ["main.rs — CorpaIs", 1.6], ["Мама: перезвони", 0], ["Музыка", 1.2]].map(([title, ratio], i) => ({ id: i + 1, title, app: "", exe: `C:\\Apps\\${i}.exe`, ratio })) },
  apps_added: ["Карты", "Рисование", "Погода"].map((name) => ({ name, target: `shell:AppsFolder\\${name}` })),
  all_apps: ["Блокнот", "Браузер", "Калькулятор", "Почта", "Steam", "Telegram"].map((name) => ({ name, target: `shell:AppsFolder\\${name}` })),
  replay_state: null,
  system_24h: true,
  glass_ready: true,
  audio_devices: { outputs: [{ id: "1", name: "Динамики", default: true }], inputs: [{ id: "2", name: "Микрофон", default: true }] },
  app_volumes: [],
  media_players: [],
  peripherals: [{ name: "ROG", level: 80, kind: "mouse" }],
  connected_devices: [{ name: "Мышь", kind: "mouse", level: 80 }, { name: "Микрофон", kind: "microphone", level: null }],
  front_window: { process: "", desktop: true, fullscreen: false, covering: false },
  open_programs: ["code.exe", "chrome.exe"],
  monitors: ["1 · 2560×1440"],
  phone_status: null,
  phone_link: { installed: true, allowed: true, notices: [
    { id: 1, app: "", source: "", title: "Мама", text: "Купи, пожалуйста, хлеба", time: minutes(3) },
    { id: 2, title: "Банк", text: "Покупка 450 ₽", time: minutes(48) },
  ] },
  phone_link_ask: true,
  agent_asks: [],
  agent_status: [
    { id: "claude", installed: true, state: "on", file: "~/.claude/settings.json" },
    { id: "codex", installed: true, state: "old", file: "~/.codex/hooks.json" },
    { id: "opencode", installed: false, state: "off", file: "~/.config/opencode/plugins/corpais.js" },
  ],
  update_check: { current: "0.7.0", available: null },
  indicators: { mic: false, camera: false, muted: false, layout: "RU", caps: false, desktop: "", vpn: "" },
  speech_status: { ready: true, local: true, downloaded: true, size: 190_085_487 },
  voice_stop: "Это пример продиктованного текста",
  ai_models: ["demo-large", "demo-small"],
};

const configs: Record<string, { hasKey: boolean }> = {};

const stored: Record<string, string> = {
  weather: JSON.stringify({ cities: [{ name: "Санкт-Петербург", region: "Россия", lat: 59.94, lon: 30.31 }], current: 0 }),
  shelf: JSON.stringify([
    { path: "C:\\Demo\\Отчёт Q3.pdf", added: minutes(12) },
    { path: "C:\\Demo\\заметки.txt", added: minutes(60 * 26) },
  ]),
};

export function mock(command: string, payload?: unknown): Promise<unknown> {
  const args = (payload ?? {}) as { name?: string; data?: string; paths?: string[]; service?: string; config?: object; key?: string; id?: string; shown?: boolean };
  switch (command) {
    case "settings_set_language": {
      const language = (payload as { language: unknown })?.language;
      if (language !== "ru" && language !== "en") return Promise.reject("Unsupported language");
      answers.settings_get = { ...(answers.settings_get as object), language };
      return Promise.resolve();
    }
    case "settings_set_island_enabled": {
      const enabled = (payload as { enabled: boolean }).enabled;
      answers.settings_get = { ...(answers.settings_get as object), islandEnabled: enabled };
      return Promise.resolve();
    }
    case "settings_save": {
      const current = answers.settings_get as { language?: string; islandEnabled?: boolean; dock?: Partial<DockSettings> };
      const next = (payload as { settings: { dock?: Partial<DockSettings> } }).settings;
      answers.settings_get = {
        ...next, language: current.language ?? "ru", islandEnabled: current.islandEnabled ?? true,
        dock: {
          ...next.dock, pins: current.dock?.pins ?? [], startPins: current.dock?.startPins ?? [], searchPins: current.dock?.searchPins ?? [],
          imported: current.dock?.imported ?? false,
          trayShown: current.dock?.trayShown ?? [], trayHidden: current.dock?.trayHidden ?? [],
        },
      };
      return Promise.resolve([]);
    }
    case "dock_pin": {
      const { name, target } = payload as { name: string; target: string };
      const shell = /^shell:AppsFolder\\/i.test(target);
      return Promise.resolve({ name, target, app: shell ? target.slice("shell:AppsFolder\\".length) : "", exe: shell ? "" : target });
    }
    case "dock_pins_update": {
      const { scope, operation } = payload as { scope: PinScope; operation: PinOperation };
      const current = answers.settings_get as { dock?: Partial<DockSettings> };
      const dock = { ...current.dock };
      const key = pinKey(scope);
      let list = [...(dock[key] ?? [])];
      switch (operation.kind) {
        case "import":
          if (scope !== "taskbar") return Promise.reject("Import is only available for the taskbar");
          if (!dock.imported) {
            if (!list.length) list = [...(answers.dock_windows_pins as Pin[] ?? [])].slice(0, 60);
            dock.imported = true;
          }
          break;
        case "add":
          if (!operation.pin.target.trim()) return Promise.reject("Missing pin target");
          if (pinIndex(list, operation.pin.target) < 0) {
            if (list.length >= 60) return Promise.reject("Pin group is full");
            list.push(operation.pin);
          }
          break;
        case "remove": {
          const at = pinIndex(list, operation.target);
          if (at >= 0) list.splice(at, 1);
          break;
        }
        case "move": {
          const at = pinIndex(list, operation.target);
          const before = operation.before === null ? list.length : pinIndex(list, operation.before);
          if (at < 0 || before < 0) return Promise.reject("Missing pin or anchor");
          if (at !== before) {
            const [pin] = list.splice(at, 1);
            list.splice(before > at ? before - 1 : before, 0, pin);
          }
          break;
        }
      }
      dock[key] = list;
      answers.settings_get = { ...current, dock };
      return Promise.resolve();
    }
    // All changes here affect the in-memory browser preview only.
    case "set_radio": {
      const { kind, on } = args as unknown as { kind: "wifi" | "bluetooth"; on: boolean };
      (answers.switches as Switches)[kind] = on;
      return Promise.resolve();
    }
    case "set_dark":
      (answers.switches as Switches).dark = (args as { on: boolean }).on;
      return Promise.resolve();
    case "set_volume":
      Object.assign(answers.volume as Volume, args);
      return Promise.resolve();
    case "set_brightness": {
      const { index, level } = args as unknown as { index: number | null; level: number };
      (answers.brightness as Screen[]).forEach((s, i) => { if (index === null || i === index) s.level = level; });
      return Promise.resolve();
    }
    case "set_default_output":
      (answers.audio_devices as Devices).outputs.forEach((d) => { d.default = d.id === args.id; });
      return Promise.resolve();
    case "set_app_volume": {
      const update = args as Partial<AppVolume>;
      const app = (answers.app_volumes as AppVolume[]).find((a) => a.pid === update.pid);
      if (app) Object.assign(app, update);
      return Promise.resolve();
    }
    // Браузерный предпросмотр не принимает и не сохраняет настоящие ключи.
    case "qbit_connect":
    case "qbit_forget":
      return Promise.reject("Подключение доступно в приложении CorpaIs");
    case "dock_tray_place": {
      const current = answers.settings_get as { dock?: { trayShown?: string[]; trayHidden?: string[] } };
      const key = args.key!;
      const shown = (current.dock?.trayShown ?? []).filter((k) => k !== key);
      const hidden = (current.dock?.trayHidden ?? []).filter((k) => k !== key);
      (args.shown ? shown : hidden).push(key);
      answers.settings_get = { ...current, dock: { ...current.dock, trayShown: shown, trayHidden: hidden } };
      return Promise.resolve();
    }
    case "ai_config":
      return Promise.resolve(configs[args.service!] ?? { baseUrl: "", model: "", speechModel: "", speechEngine: "", proxy: "", speechLanguage: "", autoInsert: false, hasKey: false });
    case "ai_save":
      configs[args.service!] = { ...args.config, hasKey: Boolean(args.key) || configs[args.service!]?.hasKey === true };
      return Promise.resolve();
    case "load":
      return Promise.resolve(stored[args.name!] ?? null);
    case "save":
      stored[args.name!] = args.data!;
      return Promise.resolve();
    case "file_info":
      return Promise.resolve(
        args.paths!.map((path) => ({ path, name: fileName(path), exists: true, size: 1, icon: null })),
      );
    case "find_apps":
    case "find_deep_files":
    case "find_files":
      return Promise.resolve([]);
    case "deep_search_status":
      return Promise.resolve({ supported: true, ready: false, phase: "off", roots: [], rows: 0, examined: 0, skipped: 0, partial: false, revision: 0, error: null });
    default:
      return Promise.resolve(answers[command]);
  }
}
