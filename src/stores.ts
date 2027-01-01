import { Schedule, emptySchedule } from "./schedule";
import { createStore } from "./store";

export type ShelfItem = { path: string; added: number };
export type Folder = { id: number; name: string; html: string; defaultName?: boolean };
export type Notes = { folders: Folder[]; current: number };

export const shelfStore = createStore<ShelfItem[]>("shelf", []);

export const notesStore = createStore<Notes>("notes", {
  folders: [{ id: 1, name: "Заметка", defaultName: true, html: "" }],
  current: 1,
});

export const scheduleStore = createStore<Schedule>("schedule", emptySchedule);

/** Новые файлы встают в начало; уже лежащие не дублируются. */
export function addToShelf(paths: string[]): void {
  const now = Date.now();
  shelfStore.set((items) => [
    ...paths.filter((p) => !items.some((i) => i.path === p)).map((path) => ({ path, added: now })),
    ...items,
  ]);
}
