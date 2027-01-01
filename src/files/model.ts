import { tr, language } from "../i18n";
// Окно «Файлы» без самого окна: пути, порядок, выделение и вкладки.

/** Имя (у найденного по дискам — весь путь), размер, время изменения в мс и пометки. */
export type Row = [name: string, size: number, modified: number, marks: number];
export type Entry = { path: string; name: string; size: number; modified: number; dir: boolean; hidden: boolean; link: boolean; away: boolean; /** Номер метки, 0 — без неё. */ tag: number };
export type Place = { kind: "home" | "desktop" | "downloads" | "documents" | "pictures" | "videos" | "music"; name: string; path: string };
export type Drive = { path: string; name: string; kind: "fixed" | "removable" | "network" | "disc"; free: number; total: number };
export type Places = { first: string | null; folders: Place[]; drives: Drive[] };
export type Item = { name: string; dir: boolean; size: number };
export type Peek = { text: string | null; image: string | null; items: Item[] | null; cut: boolean; kind: string; created: number; archive: boolean; locked: boolean };
export type Found = { typed: string; rows: Row[]; reading: number | null };
export type Act =
  | { what: "copy" | "move"; files: string[]; to: string }
  | { what: "remove" | "erase" | "twins"; files: string[] }
  | { what: "rename"; names: [path: string, name: string][] }
  | { what: "folder" | "file"; dir: string; name: string }
  | { what: "pack"; files: string[]; dir: string; stem: string; kind: "zip" | "7z"; level: "store" | "fast" | "normal" | "best"; password: string | null }
  | { what: "unpack"; archive: string; dir: string; password: string | null }
  | { what: "undo" | "redo" };
export type Outcome = { ask: string | null; trouble: string | null; locked: boolean; made: string[]; undo: string | null; redo: string | null };
export type Job = { id: number; title: string; part: number | null };

/** Чего сервер ждёт от человека. */
export type Need = { what: "signIn"; user: string; wrong: boolean } | { what: "key"; print: string };
export type Answer = { rows: Row[]; made: string[]; ask: string | null; need: Need | null };
export type Far =
  | { what: "fetch"; from: string; names: [name: string, dir: boolean][]; to: string; look: boolean }
  | { what: "put"; files: string[]; to: string }
  | { what: "erase"; at: string; names: [name: string, dir: boolean][] }
  | { what: "folder"; at: string; name: string }
  | { what: "rename"; at: string; from: string; to: string };
export type Server = { address: string; name: string; user: string };

/** Начальная страница с дисками и своими папками. */
export const HOME = "";

/** Папка на сервере: «sftp://имя@сервер/папка». Знак % в именах записан как %25. */
const FAR = /^((?:s?ftp|ftps|ssh):\/\/[^/\\]+)(\/.*)?$/i;
export const isFar = (path: string) => FAR.test(path);
const decoded = (text: string) => {
  try {
    return decodeURIComponent(text);
  } catch {
    return text;
  }
};

/** «C:\» остаётся с чертой, у остальных папок её на конце нет. */
export function tidy(path: string): string {
  const far = FAR.exec(path.trim());
  // Черта сразу после сервера — самый верх, без неё SFTP начинает со своей папки.
  if (far) return far[1] + (far[2]?.replace(/(?<=.)\/+$/, "") ?? "");
  const p = path.trim().replace(/^"(.*)"$/, "$1").replaceAll("/", "\\").replace(/(?<!^)\\+$/, "");
  return /^[a-z]:$/i.test(p) ? `${p[0].toUpperCase()}:\\` : p;
}

/** Метки по номерам, начиная с единицы. */
export const TAGS = [
  { key: "red", get name() { return tr("Красная", "Red"); }, colour: "#e5484d" },
  { key: "orange", get name() { return tr("Оранжевая", "Orange"); }, colour: "#f08030" },
  { key: "yellow", get name() { return tr("Жёлтая", "Yellow"); }, colour: "#e8b820" },
  { key: "green", get name() { return tr("Зелёная", "Green"); }, colour: "#30a46c" },
  { key: "blue", get name() { return tr("Синяя", "Blue"); }, colour: "#3b82f6" },
  { key: "purple", get name() { return tr("Фиолетовая", "Purple"); }, colour: "#9b6cf0" },
];
/** Вместо папки: всё с этой меткой, где бы оно ни лежало. */
export const tagged = (key: string) => `tag:${key}`;
export const tagOf = (folder: string) => TAGS.find((t) => tagged(t.key) === folder);
/** Как папка называется на вкладке и в пути. */
export const titleOf = (folder: string) => (folder === HOME ? tr("Начало", "Home") : tagOf(folder) ? tr(`Метка: ${tagOf(folder)!.name.toLowerCase()}`, `Tag: ${tagOf(folder)!.name.toLowerCase()}`) : nameOf(folder.replace(/^(sftp:.*)\/~$/i, "$1")));

export const join = (dir: string, name: string) => {
  if (isFar(dir)) return `${dir}${dir.endsWith("/") ? "" : "/"}${name.replace(/%/g, "%25").replace(/^\s|\s$/g, encodeURIComponent)}`;
  return dir.endsWith("\\") ? dir + name : `${dir}\\${name}`;
};
export function nameOf(path: string): string {
  const far = FAR.exec(path);
  if (far) return decoded(far[2]?.split("/").pop() || far[1].replace(/^.*:\/\/(.*@)?/, ""));
  return path.replace(/\\+$/, "").split("\\").pop() || path;
}

/** Папка выше; у диска и сетевой папки — начальная страница. */
export function parentOf(path: string): string {
  const far = FAR.exec(path);
  if (far) {
    const inner = far[2] ?? "";
    if (inner.length < 2) return HOME;
    const up = inner.slice(0, inner.lastIndexOf("/"));
    return far[1] + (up || (/^sftp:/i.test(far[1]) ? "/" : ""));
  }
  if (/^[a-z]:\\?$/i.test(path) || /^\\\\[^\\]+\\[^\\]+\\?$/.test(path)) return HOME;
  const at = path.replace(/\\+$/, "").lastIndexOf("\\");
  return at < 2 ? HOME : tidy(path.slice(0, at));
}

/** Путь по частям, от диска к самой папке. */
export function crumbs(path: string): { name: string; path: string }[] {
  const all = [];
  for (let p = path; p !== HOME; p = parentOf(p)) all.unshift({ name: parentOf(p) === HOME && p.startsWith("\\\\") ? p : isFar(p) ? nameOf(p) : titleOf(p), path: p });
  return all;
}

/** На сервере «А» и «а» — разные папки. */
export const same = (a: string, b: string) => a === b || (!isFar(a) && a.toLowerCase() === b.toLowerCase());

export const toEntry = (folder: string | null, [name, size, modified, marks]: Row): Entry => ({
  path: folder === null ? name : join(folder, name),
  name: folder === null ? nameOf(name) : name,
  size, modified,
  dir: Boolean(marks & 1), hidden: Boolean(marks & 2), link: Boolean(marks & 4), away: Boolean(marks & 8), tag: marks >> 4,
});

export const ending = (name: string) => {
  const at = name.lastIndexOf(".");
  return at > 0 ? name.slice(at + 1).toLowerCase() : "";
};
export const kindOf = (e: Entry) => (e.dir ? tr("Папка", "Folder") : ending(e.name) ? ending(e.name).toUpperCase() : tr("Файл", "File"));

export type By = "name" | "modified" | "size" | "kind";
export type Sort = { by: By; down: boolean };
/** Даты и размеры сначала показываются от больших. */
export const sortBy = (now: Sort, by: By): Sort => ({ by, down: now.by === by ? !now.down : by === "modified" || by === "size" });

const collation = { ru: new Intl.Collator("ru", { numeric: true, sensitivity: "base" }), en: new Intl.Collator("en", { numeric: true, sensitivity: "base" }) };
const plain = (text: string) => text.toLowerCase().replaceAll("ё", "е");

/** Что показать: папки вперёд, потом по столбцу. У слов из поиска порядок не важен. */
export function shown(all: Entry[], query: string, sort: Sort, hidden: boolean): Entry[] {
  const names = collation[language()];
  const words = plain(query).split(/\s+/).filter(Boolean);
  const list = all.filter((e) => (hidden || !e.hidden) && (!words.length || words.every((w) => plain(e.name).includes(w))));
  const by = (a: Entry, b: Entry) =>
    sort.by === "modified" ? a.modified - b.modified
    : sort.by === "size" ? a.size - b.size
    : sort.by === "kind" ? names.compare(ending(a.name), ending(b.name))
    : names.compare(a.name, b.name);
  return list.sort((a, b) => Number(b.dir) - Number(a.dir) || (sort.down ? by(b, a) : by(a, b)) || names.compare(a.name, b.name));
}

/** Выделенное, начало протянутого выделения и место курсора — путями: список под ними меняется. */
export type Chosen = { set: ReadonlySet<string>; anchor: string | null; at: string | null };
export const NONE: Chosen = { set: new Set(), anchor: null, at: null };

export function choose(now: Chosen, list: Entry[], index: number, keys: { ctrl?: boolean; shift?: boolean }): Chosen {
  const path = list[index]?.path;
  if (!path) return now;
  if (keys.shift) {
    const from = Math.max(0, list.findIndex((e) => e.path === (now.anchor ?? now.at)));
    const range = list.slice(Math.min(from, index), Math.max(from, index) + 1).map((e) => e.path);
    return { set: new Set(keys.ctrl ? [...now.set, ...range] : range), anchor: list[from].path, at: path };
  }
  if (!keys.ctrl) return { set: new Set([path]), anchor: path, at: path };
  const set = new Set(now.set);
  if (!set.delete(path)) set.add(path);
  return { set, anchor: path, at: path };
}

/** Без того, чего в папке больше нет. */
export function keep(now: Chosen, list: Entry[]): Chosen {
  const there = new Set(list.map((e) => e.path));
  if ([...now.set].every((p) => there.has(p)) && (!now.at || there.has(now.at))) return now;
  const still = (p: string | null) => (p && there.has(p) ? p : null);
  return { set: new Set([...now.set].filter((p) => there.has(p))), anchor: still(now.anchor), at: still(now.at) };
}

/** Следующее имя, которое начинается с набранного; одна и та же буква ведёт дальше. */
export function jump(list: Entry[], at: number, typed: string): number {
  const text = plain(typed);
  const one = [...text].every((c) => c === text[0]);
  const begin = one ? text[0] : text;
  for (let i = 0; i < list.length; i++) {
    const n = (at + i + (one ? 1 : 0) + list.length) % list.length;
    if (plain(list[n].name).startsWith(begin)) return n;
  }
  return -1;
}

/** «Новая папка», «Новая папка (2)»… */
export function freeName(taken: string[], stem: string, end = ""): string {
  const small = new Set(taken.map((t) => t.toLowerCase()));
  for (let n = 1; ; n++) {
    const name = n === 1 ? stem + end : `${stem} (${n})${end}`;
    if (!small.has(name.toLowerCase())) return name;
  }
}

/** Панель и путь, которым по ней шли. */
export type Pane = { id: number; trail: string[]; at: number };
export type Tab = { id: number; panes: Pane[]; side: number };
export type Tabs = { list: Tab[]; open: number };

export const folderOf = (pane: Pane) => pane.trail[pane.at];
const TRAIL = 50;
export function go(pane: Pane, folder: string): Pane {
  if (same(folderOf(pane), folder)) return pane;
  const trail = [...pane.trail.slice(0, pane.at + 1), folder].slice(-TRAIL);
  return { ...pane, trail, at: trail.length - 1 };
}
export const step = (pane: Pane, by: 1 | -1): Pane => ({ ...pane, at: Math.min(pane.trail.length - 1, Math.max(0, pane.at + by)) });

let last = 0;
export const newId = () => ++last;
export const newPane = (folder: string): Pane => ({ id: newId(), trail: [folder], at: 0 });
export const newTab = (folder: string): Tab => ({ id: newId(), panes: [newPane(folder)], side: 0 });

/** Для следующего раза хранятся только папки. */
export const saved = (tabs: Tabs) => JSON.stringify({ open: Math.max(0, tabs.list.findIndex((t) => t.id === tabs.open)), list: tabs.list.map((t) => ({ side: t.side, folders: t.panes.map(folderOf) })) });
export function restored(text: string | null, first: string | null): Tabs {
  let list: Tab[] = [];
  let open = 0;
  try {
    const old = JSON.parse(text ?? "") as { open: number; list: { side: number; folders: string[] }[] };
    list = old.list.filter((t) => t.folders.length > 0 && t.folders.every((f) => typeof f === "string")).map((t) => ({ id: newId(), panes: t.folders.slice(0, 2).map(newPane), side: t.side === 1 && t.folders.length > 1 ? 1 : 0 }));
    open = old.open;
  } catch {
    // Первый запуск или испорченная запись: начнём с начала.
  }
  if (first !== null || !list.length) {
    list.push(newTab(first ?? HOME));
    open = list.length - 1;
  }
  return { list, open: (list[open] ?? list[0]).id };
}
