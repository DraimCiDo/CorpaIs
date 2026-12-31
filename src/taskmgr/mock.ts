// Примеры для просмотра окна диспетчера в браузере (npm run dev, адрес /#taskmgr).
import type { App, View } from "./model";

const GB = 1024 ** 3;
const app = (name: string, kind: App["kind"], cpu: number, mb: number, count: number, vital = false): App => ({
  key: name, name, path: `C:\\Demo\\${name}.exe`, kind, vital, cpu, memory: mb * 1024 ** 2, io: cpu * 90_000, gpu: cpu / 3,
  procs: Array.from({ length: count }, (_, i) => ({
    id: `${name.length * 100 + i}:1`, pid: name.length * 100 + i, parent: i ? `${name.length * 100}:1` : null, cpu: cpu / count, memory: (mb * 1024 ** 2) / count,
    io: 0, gpu: 0, admin: false, paused: false, threads: 12, handles: 340, leak: null,
  })),
});
const view: View = {
  apps: [app("Браузер", "app", 12.4, 1900, 9), app("Редактор", "app", 3.1, 900, 4), app("Облако", "background", 0.4, 210, 1), app("dwm", "system", 1.5, 140, 1, true)],
  totals: {
    cpu: 18, cores: [20, 14, 31, 8, 12, 4, 40, 16], gpu: 6, mhz: 4200, uptime: 96_000, read: 2_400_000, write: 800_000, down: 1_200_000, up: 90_000, processes: 15, threads: 2100, handles: 88_000,
    memory: { used: 14 * GB, total: 32 * GB, cached: 9 * GB, committed: 19 * GB, limit: 40 * GB, paged: GB, fixed: GB / 2, compressed: GB / 4, pageFile: [GB / 2, 8 * GB], modified: GB / 3, standby: 9 * GB, free: 8 * GB },
    warmth: null, slowed: false, watts: 42,
    disks: [{ part: "disk:0", letters: "C:", busy: 4, read: 2_400_000, write: 800_000, wait: 0.3, queue: 0 }],
    nets: [{ part: "net:1", name: "Домашняя сеть", wifi: true, down: 1_200_000, up: 90_000, received: 3 * GB, sent: GB }],
    cards: [{ part: "gpu:1", busy: 6, own: 2 * GB, shared: GB / 5, engines: [["3D", 6], ["Копирование", 1]], celsius: 48, fan: 900, power: 21 }],
  },
};
export const manager: Record<string, unknown> = {
  tm_read: view,
  tm_about: { cpu: "Процессор", logical: 8, facts: { cpu: [{ name: "Кэш L3", value: "32 МБ" }] }, cards: [{ part: "gpu:1", name: "Видеокарта", own: 8 * GB, shared: 16 * GB }] },
  tm_details: { command: "demo.exe --open", user: "Гость", priority: "normal", efficient: false, cores: ["255", "255"], signed: "Подписано: Demo" },
  tm_threads: { threads: [{ id: 1, cpu: 400, priority: 8, state: "Ждёт", from: "ntdll.dll" }], modules: ["C:\\Demo\\a.dll"] },
  tm_files: ["C:\\Demo\\файл.txt"],
  tm_signed: "Подписано: Demo",
  tm_startup: [{ place: "mine", mine: true, name: "Облако", title: "Облако", program: "C:\\Demo\\Облако.exe", missing: false, command: "\"C:\\Demo\\Облако.exe\" --quiet", on: true }],
  tm_services: [{ name: "Spooler", title: "Диспетчер печати", state: "running", pid: 900, start: "Сразу", needed: false }],
  tm_tasks: [{ name: "Обновление", path: "\\Demo\\Обновление", windows: false, on: true, runs: false, last: 29_700_000, next: 29_701_440, result: 0, program: "C:\\Demo\\Облако.exe" }],
  tm_sockets: [{ tcp: true, local: "192.168.1.5:50122", remote: "93.184.216.34:443", state: "connected", pid: 700, name: "Браузер", path: "C:\\Demo\\Браузер.exe" }],
  tm_disks: [{ number: 0, name: "Demo SSD", kind: "SSD", size: 1000 * GB, rooms: [["C:", 300 * GB, 930 * GB]], failing: false, left: 96, celsius: 41, state: "Ресурс 96 %", about: "Работал 1234 ч (51 дн.)" }],
  tm_holders: { rows: [], cut: false },
  tm_pick: null,
  instead_now: { folders: false, tasks: false },
  tm_history: {
    apps: ["Браузер", "Редактор", "Облако"].map((name) => ({ key: `c:\\demo\\${name.toLowerCase()}.exe`, name, path: `C:\\Demo\\${name}.exe` })),
    days: Array.from({ length: 30 }, (_, d) => [0, 1, 2].map((a) => [a, (1 + ((d * 7 + a * 5) % 11)) * 5_000_000 * (3 - a), (1 + ((d * 3 + a) % 7)) * GB])),
    today: Math.floor(Date.now() / 86_400_000), since: Date.now() - 40 * 86_400_000, processors: 8,
  },
};
