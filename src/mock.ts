import { fileName } from "./platform";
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
  switches: { wifi: true, bluetooth: true, network: "Домашняя сеть", dark: true },
  bluetooth_devices: [{ name: "Наушники", connected: true, battery: 80 }],
  brightness: [{ name: "Монитор", level: 40 }],
  load_meter: { cpu: 39, memory: 61, gpu: 12, down: 2_300_000, up: 165_000 },
  settings_get: {
    autostart: false, hideFullscreen: true, autoHide: false, through: false, showInCapture: false,
    monitor: 0, offset: 0, scale: 100, theme: "dark", accent: "#8ea2ff", opacityClosed: 100,
    opacityOpen: 100, seconds: false, character: "cat", holiday: "off", hiddenTabs: [], pillTemperature: true, rainWarning: true, autoUpdate: true,
    hotkeys: { toggle: "ctrl+alt+i", command: "alt+space" },
  },
  settings_save: [],
  replay_state: null,
  system_24h: true,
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
    { id: 1, title: "Мама", text: "Купи, пожалуйста, хлеба", time: minutes(3) },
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
  const args = (payload ?? {}) as { name?: string; data?: string; paths?: string[]; service?: string; config?: object; key?: string };
  switch (command) {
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
    case "find_files":
      return Promise.resolve([]);
    default:
      return Promise.resolve(answers[command]);
  }
}
