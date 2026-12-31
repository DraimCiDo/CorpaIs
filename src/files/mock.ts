// Примеры для просмотра окна «Файлы» в браузере: #files.
import type { SpaceMap } from "./treemap";
import type { Outcome, Peek, Places, Row } from "./model";

const GB = 1024 ** 3;
const places: Places = {
  first: null,
  folders: [{ kind: "home", name: "Домашняя папка", path: "C:\\Users\\Гость" }, { kind: "downloads", name: "Загрузки", path: "C:\\Users\\Гость\\Загрузки" }, { kind: "documents", name: "Документы", path: "C:\\Users\\Гость\\Документы" }],
  drives: [{ path: "C:\\", name: "Система", kind: "fixed", free: 180 * GB, total: 930 * GB }, { path: "D:\\", name: "Архив", kind: "fixed", free: 40 * GB, total: 1800 * GB }],
};
const rows: Row[] = [["Поездка", 0, Date.UTC(2026, 10, 2, 9), 1], ["Проекты", 0, Date.UTC(2026, 11, 20, 14), 1], ["Отчёт.docx", 48_200, Date.UTC(2026, 11, 28, 10), 16], ["Фото 2.jpg", 3_400_000, Date.UTC(2026, 7, 14, 18), 0], ["Фото 10.jpg", 2_900_000, Date.UTC(2026, 7, 14, 19), 0], ["Архив.zip", 88_000_000, Date.UTC(2026, 5, 1, 12), 0]];
const peek: Peek = { text: "Пример текста", image: null, items: null, cut: false, kind: "Документы", created: Date.UTC(2026, 11, 1), archive: false, locked: false };
const done: Outcome = { ask: null, trouble: null, locked: false, made: [], undo: null, redo: null };
const map: SpaceMap = {
  id: 0, part: false,
  spots: [["Документы", -1, 9000, -10], ["Видео", 0, 5000, -3], ["фильм.mkv", 1, 3000, 3], ["отпуск.mp4", 1, 1500, 3], ["Проекты", 0, 2500, -8], ["модель.bin", 4, 1400, 9], ["исходники.zip", 4, 700, 6], ["альбом.flac", 0, 800, 4], ["отчёт.pdf", 0, 400, 5]],
};
export const files: Record<string, unknown> = {
  fx_places: places, fx_list: rows, fx_pictures: [], fx_peek: peek, fx_size: [91_000_000, 12], fx_held: { paths: [], cut: false, number: 1 }, fx_servers: [{ address: "sftp://guest@example.com/~", name: "example.com", user: "guest" }], fx_far_list: { rows, made: [], ask: null, need: null }, fx_far: { rows: [], made: [], ask: null, need: null }, fx_act: done, fx_names: ["Фото 1.jpg", "Фото 2.jpg"],
  fx_away: {
    into: "C:\\Users\\Гость\\Загрузки",
    ways: [{ id: 1, sends: true, name: "Поездка и ещё 2", code: "7K2M-9QXD-4TRB-HW3E", stage: "goes", straight: true, done: 0.4 * GB, total: 1.2 * GB, speed: 11_000_000, left: 75, people: 1, trouble: null, made: [] }],
    rest: [{ id: "7", sends: false, name: "Фильм.mkv", percent: 63 }],
  },
  fx_map: map, fx_tags: ["red", "green"], fx_pairs: [{ id: "1", paths: ["C:\\Users\\Гость\\Документы", "D:\\Документы"], last: 1798700000 }],
  fx_same: { part: false, groups: [{ size: 88_000_000, files: [["D:\\Архив.zip", Date.UTC(2026, 5, 1)], ["C:\\Users\\Гость\\Загрузки\\Архив (1).zip", Date.UTC(2026, 6, 1)]] }] },
  fx_compare: { known: false, cut: false, rows: [{ name: "Отчёт.docx", on: 1, what: "newer", size: 48_200 }, { name: "Поездка\\план.txt", on: 0, what: "new", size: 900 }] },
  fx_sync: { ask: null, came: [1, 1], went: [0, 0], both: 0, troubles: [], more: 0, again: false, stopped: false },
};
