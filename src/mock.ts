// Примеры данных для просмотра интерфейса в браузере.
const minutes = (n: number) => Date.now() - n * 60_000;

const answers: Record<string, unknown> = {
  battery: { percent: 82, charging: false },
  clips: [
    { id: 1, text: "https://tauri.app", preview: null, source: "chrome", created: minutes(1), pinned: true },
    { id: 2, text: "npm run tauri dev", preview: null, source: "WindowsTerminal", created: minutes(4), pinned: false },
    { id: 3, text: "Встречу перенесли на четверг, 15:00.", preview: null, source: "Telegram", created: minutes(31), pinned: false },
  ],
  clipboard_text: "ghbdtn! Этот текст набрали не в той раскладке.",
  media: { key: "demo", title: "Название трека", artist: "Исполнитель", playing: true, position: 85, duration: 215, art: null },
  volume: { level: 62, muted: false, device: "Динамики" },
  shortcuts: ["Проводник", "Блокнот", "PowerShell"].map((name) => ({ name, target: name, icon: null })),
};

export const mock = (command: string, _payload?: unknown): Promise<unknown> =>
  Promise.resolve(answers[command]);
