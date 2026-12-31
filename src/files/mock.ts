// Примеры для просмотра окна «Файлы» в браузере: #files.
import type { Outcome, Peek, Places, Row } from "./model";

const GB = 1024 ** 3;
const places: Places = {
  first: null,
  folders: [{ kind: "home", name: "Домашняя папка", path: "C:\\Users\\Гость" }, { kind: "downloads", name: "Загрузки", path: "C:\\Users\\Гость\\Загрузки" }, { kind: "documents", name: "Документы", path: "C:\\Users\\Гость\\Документы" }],
  drives: [{ path: "C:\\", name: "Система", kind: "fixed", free: 180 * GB, total: 930 * GB }, { path: "D:\\", name: "Архив", kind: "fixed", free: 40 * GB, total: 1800 * GB }],
};
const rows: Row[] = [["Поездка", 0, Date.UTC(2026, 10, 2, 9), 1], ["Проекты", 0, Date.UTC(2026, 11, 20, 14), 1], ["Отчёт.docx", 48_200, Date.UTC(2026, 11, 28, 10), 0], ["Фото 2.jpg", 3_400_000, Date.UTC(2026, 7, 14, 18), 0], ["Фото 10.jpg", 2_900_000, Date.UTC(2026, 7, 14, 19), 0], ["Архив.zip", 88_000_000, Date.UTC(2026, 5, 1, 12), 0]];
const peek: Peek = { text: "Пример текста", image: null, items: null, cut: false, kind: "Документы", created: Date.UTC(2026, 11, 1), archive: false, locked: false };
const done: Outcome = { ask: null, trouble: null, locked: false, made: [], undo: null, redo: null };
export const files: Record<string, unknown> = {
  fx_places: places, fx_list: rows, fx_pictures: [], fx_peek: peek, fx_size: [91_000_000, 12], fx_held: { paths: [], cut: false }, fx_act: done, fx_names: ["Фото 1.jpg", "Фото 2.jpg"],
};
